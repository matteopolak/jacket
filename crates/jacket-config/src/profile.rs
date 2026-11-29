//! Build profiles: `debug`, `release` and `bench` built in, `[profile.<name>]` over them.
//!
//! A built-in profile is never written into `jacket.toml`. `[profile.debug]`, `[profile.release]`
//! and `[profile.bench]` change only the keys they set; every other key keeps the built-in value.
//! Any other `[profile.<name>]` starts from the profile its `inherits` names (default `debug`).
//! `bench` itself starts from the resolved `release`, so `[profile.release]` reaches benchmarks.
//! See `docs/tools/build-profiles.md`.
use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::Config;

/// The profiles that exist without being written, in the order they are listed.
pub const BUILT_IN: [&str; 3] = ["debug", "release", "bench"];

/// The profile a command uses when none is selected.
pub const DEFAULT: &str = "debug";

/// One `[profile.<name>]`: the settings it changes. A key left out keeps the value of the
/// profile it starts from.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Profile {
    /// The profile this one starts from. Default `debug`; not allowed on a built-in profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherits: Option<String>,
    /// The optimization level, 0 to 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opt_level: Option<OptLevel>,
    /// Bounds, null-pointer, overflow and cast checks, and stack traces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_checks: Option<bool>,
    /// Native debug information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug_info: Option<bool>,
    /// The code generator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<Backend>,
    /// More jaic flags, added as written. A set list replaces the inherited one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jaic_flags: Option<Vec<String>>,
}

/// The keys of a `[profile.<name>]`, in the order they are printed.
pub const KEYS: &[&str] = &[
    "inherits",
    "opt-level",
    "runtime-checks",
    "debug-info",
    "backend",
    "jaic-flags",
];

/// An optimization level from 0 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct OptLevel(pub u8);

impl<'de> Deserialize<'de> for OptLevel {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let level = i64::deserialize(d)?;

        u8::try_from(level)
            .ok()
            .filter(|level| *level <= 3)
            .map(OptLevel)
            .ok_or_else(|| serde::de::Error::custom("opt-level must be 0, 1, 2 or 3"))
    }
}

/// The code generator a profile asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// jaic's choice: cranelift for an unoptimized build, llvm for an optimized one.
    #[default]
    Auto,
    Llvm,
    Cranelift,
}

impl Backend {
    fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Llvm => "llvm",
            Self::Cranelift => "cranelift",
        }
    }
}

/// Where a resolved setting came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The built-in default of this profile.
    BuiltIn(&'static str),
    /// This `[profile.<name>]` of `jacket.toml`.
    File(String),
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BuiltIn(name) => write!(f, "built-in {name}"),
            Self::File(name) => write!(f, "[profile.{name}]"),
        }
    }
}

/// A value and the profile that set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set<T> {
    pub value: T,
    pub from: Origin,
}

fn built_in<T>(value: T, name: &'static str) -> Set<T> {
    Set {
        value,
        from: Origin::BuiltIn(name),
    }
}

/// Every setting of a profile, with the defaults filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// The profile's name: the build folder is called this.
    pub name: String,
    pub opt_level: Set<u8>,
    pub runtime_checks: Set<bool>,
    pub debug_info: Set<bool>,
    pub backend: Set<Backend>,
    pub jaic_flags: Set<Vec<String>>,
}

/// A jaic flag a profile adds, and the flags on the command line that replace it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flag {
    /// The flag and its value, if it takes one.
    pub args: Vec<String>,
    /// The command line gives this setting itself when it carries one of these.
    pub yields_to: &'static [&'static str],
}

/// The jaic flags that pick a flavor (`-o` and its neighbours), each of which decides the
/// runtime checks.
const FLAVORS: &[&str] = &["-o", "-optimized", "-od", "-optimized_debug", "-very_debug"];

/// The jaic flags that pick an optimization level.
const LEVELS: &[&str] = &[
    "-o",
    "-optimized",
    "-od",
    "-optimized_debug",
    "-very_debug",
    "-O0",
    "-O1",
    "-O2",
    "-O3",
];

impl Resolved {
    fn debug() -> Self {
        let name = "debug";

        Self {
            name: name.into(),
            opt_level: built_in(0, name),
            runtime_checks: built_in(true, name),
            debug_info: built_in(true, name),
            backend: built_in(Backend::Auto, name),
            jaic_flags: built_in(Vec::new(), name),
        }
    }

    fn release() -> Self {
        let name = "release";

        Self {
            name: name.into(),
            opt_level: built_in(2, name),
            runtime_checks: built_in(false, name),
            debug_info: built_in(true, name),
            backend: built_in(Backend::Auto, name),
            jaic_flags: built_in(Vec::new(), name),
        }
    }

    /// These settings with the ones `over` sets in their place.
    fn layer(mut self, over: &Profile, from: &Origin) -> Self {
        fn put<T: Clone>(slot: &mut Set<T>, value: Option<&T>, from: &Origin) {
            if let Some(value) = value {
                *slot = Set {
                    value: value.clone(),
                    from: from.clone(),
                };
            }
        }

        put(
            &mut self.opt_level,
            over.opt_level.map(|l| l.0).as_ref(),
            from,
        );
        put(&mut self.runtime_checks, over.runtime_checks.as_ref(), from);
        put(&mut self.debug_info, over.debug_info.as_ref(), from);
        put(&mut self.backend, over.backend.as_ref(), from);
        put(&mut self.jaic_flags, over.jaic_flags.as_ref(), from);
        self
    }

    /// The jaic flags these settings stand for, in command-line order. The built-in `debug`
    /// stands for none, so a plain build is the plain `jaic` command line.
    ///
    /// ```
    /// let config = jacket_config::Config::default();
    /// let release = jacket_config::profile::resolve(&config, "release").unwrap();
    /// let flags: Vec<_> = release.flags().into_iter().flat_map(|f| f.args).collect();
    /// assert_eq!(flags, ["-O2", "-no_runtime_checks"]);
    /// ```
    pub fn flags(&self) -> Vec<Flag> {
        let level = self.opt_level.value;
        let mut out = Vec::new();

        if level != 0 {
            out.push(Flag {
                args: vec![format!("-O{level}")],
                yields_to: LEVELS,
            });
        }

        if !self.runtime_checks.value {
            out.push(Flag {
                args: vec!["-no_runtime_checks".into()],
                yields_to: FLAVORS,
            });
        }

        if !self.debug_info.value {
            out.push(Flag {
                args: vec!["-no_debug_info".into()],
                yields_to: &["-no_debug_info"],
            });
        }

        if self.backend.value != Backend::Auto {
            out.push(Flag {
                args: vec!["-backend".into(), self.backend.value.name().into()],
                yields_to: &["-backend"],
            });
        }

        for flag in &self.jaic_flags.value {
            out.push(Flag {
                args: vec![flag.clone()],
                yields_to: &[],
            });
        }

        out
    }

    /// The settings as a `[profile.<name>]` table, each line with where it came from, then the
    /// jaic flags they stand for.
    ///
    /// ```
    /// let config = jacket_config::parse("[profile.release]\ndebug-info = false\n").unwrap();
    /// let text = jacket_config::profile::resolve(&config, "release")
    ///     .unwrap()
    ///     .show();
    /// assert!(
    ///     text.contains("debug-info = false      # [profile.release]\n"),
    ///     "{text}"
    /// );
    /// assert!(
    ///     text.ends_with("# jaic flags: -O2 -no_runtime_checks -no_debug_info\n"),
    ///     "{text}"
    /// );
    /// ```
    pub fn show(&self) -> String {
        let flags: Vec<String> = self.jaic_flags.value.iter().map(|f| quote(f)).collect();
        let rows = [
            (
                format!("opt-level = {}", self.opt_level.value),
                &self.opt_level.from,
            ),
            (
                format!("runtime-checks = {}", self.runtime_checks.value),
                &self.runtime_checks.from,
            ),
            (
                format!("debug-info = {}", self.debug_info.value),
                &self.debug_info.from,
            ),
            (
                format!("backend = \"{}\"", self.backend.value.name()),
                &self.backend.from,
            ),
            (
                format!("jaic-flags = [{}]", flags.join(", ")),
                &self.jaic_flags.from,
            ),
        ];
        let width = rows.iter().map(|(row, _)| row.len()).max().unwrap_or(0);
        let mut out = format!("[profile.{}]\n", self.name);

        for (row, from) in rows {
            let _ = writeln!(out, "{row:width$}  # {from}");
        }

        let args: Vec<String> = self.flags().into_iter().flat_map(|f| f.args).collect();
        let args = if args.is_empty() {
            "(none)".to_string()
        } else {
            args.join(" ")
        };
        let _ = writeln!(out, "# jaic flags: {args}");

        out
    }
}

fn quote(text: &str) -> String {
    toml::Value::String(text.to_string()).to_string()
}

/// Every profile name `config` knows: the built-in ones, then its own `[profile.<name>]`.
pub fn names(config: &Config) -> Vec<&str> {
    let mut names: Vec<&str> = BUILT_IN.to_vec();

    names.extend(
        config
            .profile
            .keys()
            .map(String::as_str)
            .filter(|name| !BUILT_IN.contains(name)),
    );
    names
}

/// The settings of profile `name`, or why there is no such profile (naming the nearest one).
pub fn resolve(config: &Config, name: &str) -> Result<Resolved, String> {
    resolve_from(config, name, &mut Vec::new())
}

fn resolve_from<'a>(
    config: &'a Config,
    name: &'a str,
    seen: &mut Vec<&'a str>,
) -> Result<Resolved, String> {
    if seen.contains(&name) {
        seen.push(name);

        return Err(format!(
            "profiles inherit in a circle: {}",
            seen.iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(" -> ")
        ));
    }

    seen.push(name);
    let own = config.profile.get(name);
    let base = match name {
        "debug" => Resolved::debug(),
        "release" => Resolved::release(),
        "bench" => {
            let mut bench = resolve_from(config, "release", seen)?;

            bench.debug_info = built_in(false, "bench");
            bench
        }
        _ => {
            let Some(own) = own else {
                return Err(unknown(config, name));
            };
            let parent = own.inherits.as_deref().unwrap_or(DEFAULT);

            if parent != DEFAULT && !names(config).contains(&parent) {
                return Err(format!(
                    "`profile.{name}.inherits` names no profile `{parent}`{}",
                    near(&names(config), parent)
                ));
            }

            resolve_from(config, parent, seen)?
        }
    };
    let mut resolved = match own {
        Some(own) => base.layer(own, &Origin::File(name.to_string())),
        None => base,
    };

    resolved.name = name.to_string();
    Ok(resolved)
}

fn unknown(config: &Config, name: &str) -> String {
    unknown_name(name, &names(config))
}

/// The error for a profile `name` that is none of `known`, naming the nearest one.
pub fn unknown_name(name: &str, known: &[&str]) -> String {
    format!("no profile `{name}`{}", near(known, name))
}

fn near(known: &[&str], name: &str) -> String {
    match crate::schema::closest(name, known) {
        Some(near) => format!("\nhelp: did you mean `{near}`?"),
        None => format!(
            "\nnote: the profiles are {}",
            known
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Why the `[profile.<name>]` tables of `config` are invalid, if they are: a name that cannot be
/// a folder, `inherits` on a built-in profile, a parent that does not exist, or a circle.
pub fn validate(profiles: &BTreeMap<String, Profile>, config: &Config) -> Result<(), String> {
    for (name, profile) in profiles {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "profile name `{name}` may hold only letters, digits, `-` and `_`"
            ));
        }

        if BUILT_IN.contains(&name.as_str()) && profile.inherits.is_some() {
            return Err(format!(
                "`profile.{name}.inherits` is not allowed: `{name}` is built in, and its unset keys keep the built-in values"
            ));
        }

        resolve(config, name)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        crate::parse(text).unwrap()
    }

    fn flags(config: &Config, name: &str) -> Vec<String> {
        resolve(config, name)
            .unwrap()
            .flags()
            .into_iter()
            .flat_map(|f| f.args)
            .collect()
    }

    #[test]
    fn the_built_in_profiles_need_no_table() {
        let none = Config::default();
        let debug = resolve(&none, "debug").unwrap();
        let release = resolve(&none, "release").unwrap();

        assert_eq!(
            (
                debug.opt_level.value,
                debug.runtime_checks.value,
                debug.debug_info.value
            ),
            (0, true, true)
        );
        assert_eq!(
            (
                release.opt_level.value,
                release.runtime_checks.value,
                release.debug_info.value
            ),
            (2, false, true)
        );
        // A plain build is jaic's plain command line; release is what `-o` sets.
        assert!(flags(&none, "debug").is_empty());
        assert_eq!(flags(&none, "release"), ["-O2", "-no_runtime_checks"]);
        assert_eq!(
            flags(&none, "bench"),
            ["-O2", "-no_runtime_checks", "-no_debug_info"]
        );
        assert_eq!(debug.backend.from, Origin::BuiltIn("debug"));
    }

    #[test]
    fn a_built_in_table_changes_only_the_keys_it_sets() {
        let with = config("[profile.release]\ndebug-info = false\n");
        let release = resolve(&with, "release").unwrap();

        assert_eq!(release.opt_level.value, 2);
        assert!(!release.runtime_checks.value);
        assert_eq!(release.opt_level.from, Origin::BuiltIn("release"));
        assert_eq!(
            release.debug_info,
            Set {
                value: false,
                from: Origin::File("release".into())
            }
        );
        assert_eq!(
            flags(&with, "release"),
            ["-O2", "-no_runtime_checks", "-no_debug_info"]
        );
        let with = config("[profile.debug]\nopt-level = 1\nbackend = \"llvm\"\n");

        assert_eq!(flags(&with, "debug"), ["-O1", "-backend", "llvm"]);
        // bench starts from the resolved release, so `[profile.release]` reaches it.
        let with = config("[profile.release]\nopt-level = 3\n");

        assert_eq!(
            flags(&with, "bench"),
            ["-O3", "-no_runtime_checks", "-no_debug_info"]
        );
    }

    #[test]
    fn a_custom_profile_starts_from_debug_or_what_it_inherits() {
        let with = config(
            "[profile.fast-debug]\nopt-level = 1\n\
             [profile.lto]\ninherits = \"release\"\nopt-level = 3\njaic-flags = [\"-no_inline\"]\n\
             [profile.lto-checked]\ninherits = \"lto\"\nruntime-checks = true\n",
        );

        assert_eq!(flags(&with, "fast-debug"), ["-O1"]);
        assert_eq!(
            flags(&with, "lto"),
            ["-O3", "-no_runtime_checks", "-no_inline"]
        );
        let checked = resolve(&with, "lto-checked").unwrap();

        assert_eq!(checked.name, "lto-checked");
        assert_eq!(checked.opt_level.from, Origin::File("lto".into()));
        assert_eq!(flags(&with, "lto-checked"), ["-O3", "-no_inline"]);
        // An empty list clears the inherited flags.
        let with = config(
            "[profile.a]\njaic-flags = [\"-no_inline\"]\n[profile.b]\ninherits = \"a\"\njaic-flags = []\n",
        );

        assert!(flags(&with, "b").is_empty());
    }

    #[test]
    fn an_unknown_profile_names_the_nearest_one() {
        let with = config("[profile.ci]\nopt-level = 1\n");

        assert_eq!(
            resolve(&with, "relase").unwrap_err(),
            "no profile `relase`\nhelp: did you mean `release`?"
        );
        assert_eq!(
            resolve(&with, "zzzzzz").unwrap_err(),
            "no profile `zzzzzz`\nnote: the profiles are `debug`, `release`, `bench`, `ci`"
        );
    }

    #[test]
    fn bad_tables_fail_the_load() {
        let error = |text: &str| crate::parse(text).unwrap_err();

        assert_eq!(
            error("[profile.ci]\ninherits = \"relase\"\n"),
            "`profile.ci.inherits` names no profile `relase`\nhelp: did you mean `release`?"
        );
        assert_eq!(
            error("[profile.a]\ninherits = \"b\"\n[profile.b]\ninherits = \"a\"\n"),
            "profiles inherit in a circle: `a` -> `b` -> `a`"
        );
        assert!(
            error("[profile.release]\ninherits = \"debug\"\n")
                .starts_with("`profile.release.inherits` is not allowed")
        );
        assert!(error("[profile.ci]\nopt-level = 4\n").contains("opt-level must be 0, 1, 2 or 3"));
        assert!(error("[profile.ci]\nbackend = \"gcc\"\n").contains("unknown variant `gcc`"));
        assert!(error("[profile.\"a b\"]\nopt-level = 1\n").starts_with("profile name `a b`"));
        assert_eq!(
            error("[profile.release]\nopt-levl = 3\n"),
            "unknown setting `profile.release.opt-levl` in jacket.toml (line 2)\nhelp: did you mean `profile.release.opt-level`?"
        );
    }

    #[test]
    fn show_prints_every_setting_and_where_it_came_from() {
        let with = config("[profile.ci]\ninherits = \"release\"\njaic-flags = [\"-no_inline\"]\n");

        assert_eq!(
            resolve(&with, "ci").unwrap().show(),
            "[profile.ci]\n\
             opt-level = 2                # built-in release\n\
             runtime-checks = false       # built-in release\n\
             debug-info = true            # built-in release\n\
             backend = \"auto\"             # built-in release\n\
             jaic-flags = [\"-no_inline\"]  # [profile.ci]\n\
             # jaic flags: -O2 -no_runtime_checks -no_inline\n"
        );
        assert!(
            resolve(&Config::default(), "debug")
                .unwrap()
                .show()
                .ends_with("# jaic flags: (none)\n")
        );
    }
}
