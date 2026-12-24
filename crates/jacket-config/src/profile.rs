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
    /// Leave symbols and debug information out of the linked program. Wins over `debug-info`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip: Option<bool>,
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
    "strip",
    "backend",
    "jaic-flags",
];

/// An optimization level from 0 to 3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// jaic's choice: direct for an unoptimized build, llvm for an optimized one.
    #[default]
    Auto,
    Llvm,
    /// jaic IR compiled by the `direct` backend, written here (`crates/jaic-direct/src/lib.rs`).
    /// What `auto` picks for an unoptimized build.
    Direct,
}

impl Backend {
    /// The name `jacket.toml` and `-backend` use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Llvm => "llvm",
            Self::Direct => "direct",
        }
    }

    /// The backend `name` (`llvm`, `direct`), as `-backend` takes it.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Llvm, Self::Direct]
            .into_iter()
            .find(|backend| backend.name() == name)
    }
}

impl<'de> Deserialize<'de> for Backend {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;

        const NAMES: &[&str] = &["auto", "llvm", "direct"];

        match String::deserialize(deserializer)?.as_str() {
            "auto" => Ok(Self::Auto),
            "llvm" => Ok(Self::Llvm),
            "direct" => Ok(Self::Direct),
            "cranelift" => Err(Error::custom(
                "the Cranelift backend was removed: use `backend = \"direct\"`, jaic's own code \
                 generator, which `auto` picks for unoptimized builds",
            )),
            other => Err(Error::unknown_variant(other, NAMES)),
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
    /// A jaic flag on the command line (`jacket build --release -- -O3`).
    CommandLine,
}

impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BuiltIn(name) => write!(f, "built-in {name}"),
            Self::File(name) => write!(f, "[profile.{name}]"),
            Self::CommandLine => f.write_str("command line"),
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
    pub strip: Set<bool>,
    pub backend: Set<Backend>,
    pub jaic_flags: Set<Vec<String>>,
}

impl Resolved {
    fn debug() -> Self {
        let name = "debug";

        Self {
            name: name.into(),
            opt_level: built_in(0, name),
            runtime_checks: built_in(true, name),
            debug_info: built_in(true, name),
            strip: built_in(false, name),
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
            strip: built_in(false, name),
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
        put(&mut self.strip, over.strip.as_ref(), from);
        put(&mut self.backend, over.backend.as_ref(), from);
        put(&mut self.jaic_flags, over.jaic_flags.as_ref(), from);
        self
    }

    /// These settings with the ones jaic's `flags` choose in their place, from `from`, as jaic
    /// reads them: `-O<n>` over the flavors' level, the flavors (`-o`, `-od`, `-very_debug`) and
    /// `-no_runtime_checks` for the checks, `-no_debug_info` and `-backend`. Other flags change
    /// nothing.
    ///
    /// ```
    /// use jacket_config::profile::{Origin, resolve};
    ///
    /// let release = resolve(&jacket_config::Config::default(), "release").unwrap();
    /// let fast = release.with_flags(&["-O3", "-no_debug_info"], &Origin::CommandLine);
    /// assert_eq!(
    ///     (
    ///         fast.name.as_str(),
    ///         fast.opt_level.value,
    ///         fast.debug_info.value
    ///     ),
    ///     ("release", 3, false)
    /// );
    /// assert_eq!(fast.opt_level.from, Origin::CommandLine);
    /// ```
    #[must_use]
    pub fn with_flags<S: AsRef<str>>(mut self, flags: &[S], from: &Origin) -> Self {
        fn set<T>(slot: &mut Set<T>, value: T, from: &Origin) {
            *slot = Set {
                value,
                from: from.clone(),
            };
        }

        let mut level = None;
        let mut flavor = None;
        let mut iter = flags.iter().map(AsRef::as_ref);

        while let Some(flag) = iter.next() {
            match flag {
                "-O0" | "-O1" | "-O2" | "-O3" => level = flag[2..].parse::<u8>().ok(),
                "-o" | "-optimized" => flavor = Some((2, false)),
                "-od" | "-optimized_debug" => flavor = Some((1, true)),
                "-very_debug" => flavor = Some((0, true)),
                "-no_runtime_checks" => set(&mut self.runtime_checks, false, from),
                "-no_debug_info" => set(&mut self.debug_info, false, from),
                "-backend" => {
                    if let Some(backend) = iter.next().and_then(Backend::named) {
                        set(&mut self.backend, backend, from);
                    }
                }
                _ => {}
            }
        }

        if let Some((flavor_level, checks)) = flavor {
            set(&mut self.opt_level, flavor_level, from);

            if !(checks && flags.iter().any(|f| f.as_ref() == "-no_runtime_checks")) {
                set(&mut self.runtime_checks, checks, from);
            }
        }

        if let Some(level) = level {
            set(&mut self.opt_level, level, from);
        }

        self
    }

    /// The settings as the value of jaic's `-build_settings`, which hands them to the compiler as
    /// data: `apply_build_profile` (`Extensions/Build_Profile`) writes them into a workspace's
    /// options.
    ///
    /// ```
    /// let config = jacket_config::Config::default();
    /// let release = jacket_config::profile::resolve(&config, "release").unwrap();
    /// assert_eq!(
    ///     release.data().to_flag(),
    ///     r#"profile = "release", opt-level = 2, runtime-checks = false, debug-info = true, backend = "auto", jaic-flags = []"#
    /// );
    /// ```
    pub fn data(&self) -> Data {
        Data {
            profile: self.name.clone(),
            opt_level: OptLevel(self.opt_level.value),
            runtime_checks: self.runtime_checks.value,
            debug_info: self.debug_info.value,
            strip: self.strip.value,
            backend: self.backend.value,
            jaic_flags: self.jaic_flags.value.clone(),
            output_path: None,
            intermediate_path: None,
        }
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
    ///     text.contains("# jaic flags: -build_settings 'profile = \"release\", opt-level = 2, runtime-checks = false, debug-info = false,"),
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
            (format!("strip = {}", self.strip.value), &self.strip.from),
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

        let mut args = format!("-build_settings '{}'", self.data().to_flag());

        for flag in &self.jaic_flags.value {
            args.push(' ');
            args.push_str(flag);
        }

        let _ = writeln!(out, "# jaic flags: {args}");

        out
    }
}

/// A build's settings as jaic takes them: the value of `-build_settings`, a TOML inline table
/// with the keys of `[profile.<name>]` (no `inherits`), `profile` (the profile they started from)
/// and the folders the build's output goes to. A key left out has the built-in `debug` value. See
/// `docs/tools/build-profiles.md`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Data {
    /// The profile the settings started from; empty for settings made from jaic's flags alone.
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub opt_level: OptLevel,
    #[serde(default = "yes")]
    pub runtime_checks: bool,
    #[serde(default = "yes")]
    pub debug_info: bool,
    /// Leave symbols and debug information out of the linked program; written only when on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip: bool,
    #[serde(default)]
    pub backend: Backend,
    /// The profile's `jaic-flags`. jacket passes them to jaic as flags too; here they are only
    /// for the metaprogram to read.
    #[serde(default)]
    pub jaic_flags: Vec<String>,
    /// The folder the program goes to, and the one for its object files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intermediate_path: Option<String>,
}

fn yes() -> bool {
    true
}

impl Default for Data {
    fn default() -> Self {
        Self::base()
    }
}

impl Data {
    /// The settings of a build given no profile: `debug`'s values, with no profile name. jaic
    /// starts from these and puts its flags in.
    pub fn base() -> Self {
        Self {
            profile: String::new(),
            ..Resolved::debug().data()
        }
    }

    /// The `-build_settings` value `text` as data, or why it is not one.
    ///
    /// ```
    /// let data =
    ///     jacket_config::profile::Data::parse(r#"{ profile = "fast", opt-level = 3 }"#).unwrap();
    /// assert_eq!((data.opt_level.0, data.runtime_checks), (3, true));
    /// assert!(jacket_config::profile::Data::parse("fast").is_err());
    /// ```
    pub fn parse(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Wrapped {
            profile: Data,
        }

        let body = text.trim();
        let table = if body.starts_with('{') {
            body.to_string()
        } else {
            format!("{{ {body} }}")
        };

        toml::from_str::<Wrapped>(&format!("profile = {table}"))
            .map(|wrapped| wrapped.profile)
            .map_err(|error| {
                if body.contains('=') {
                    format!("`-build_settings`: {}", error.message())
                } else {
                    "`-build_settings` takes a TOML inline table, such as `{ profile = \"release\", opt-level = 2 }`, braces optional"
                        .into()
                }
            })
    }

    /// The data as one `-build_settings` value, every key written out, without the table's braces.
    /// On macOS `AppKit` reads a process's `-key value` arguments as user defaults and parses a
    /// value starting with `{` as a property list, printing an error into the program's stderr
    /// when a program run by `jaic -run` uses `AppKit`; a value starting with a key is a plain string.
    pub fn to_flag(&self) -> String {
        let flags: Vec<String> = self.jaic_flags.iter().map(|f| quote(f)).collect();
        let strip = if self.strip {
            ", strip = true"
        } else {
            ""
        };
        let mut out = format!(
            "profile = {}, opt-level = {}, runtime-checks = {}, debug-info = {}{strip}, backend = \"{}\", jaic-flags = [{}]",
            quote(&self.profile),
            self.opt_level.0,
            self.runtime_checks,
            self.debug_info,
            self.backend.name(),
            flags.join(", ")
        );

        for (key, value) in [
            ("output-path", &self.output_path),
            ("intermediate-path", &self.intermediate_path),
        ] {
            if let Some(value) = value {
                let _ = write!(out, ", {key} = {}", quote(value));
            }
        }

        out
    }

    /// Whether a workspace built with these settings differs from one built with the defaults
    /// (opt-level 0, runtime checks and debug info on, nothing stripped). The backend and
    /// `jaic-flags` hold for the whole build, and the folders only say where the output goes, so
    /// they do not count.
    pub fn changes_settings(&self) -> bool {
        self.opt_level.0 != 0 || !self.runtime_checks || !self.debug_info || self.strip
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

    /// What profile `name` hands jaic: opt-level, runtime checks, debug info, backend and
    /// `jaic-flags`.
    fn data(config: &Config, name: &str) -> (u8, bool, bool, &'static str, Vec<String>) {
        let data = resolve(config, name).unwrap().data();

        (
            data.opt_level.0,
            data.runtime_checks,
            data.debug_info,
            data.backend.name(),
            data.jaic_flags,
        )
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
        // Release is what `-o` sets.
        assert_eq!(data(&none, "debug"), (0, true, true, "auto", vec![]));
        assert_eq!(data(&none, "release"), (2, false, true, "auto", vec![]));
        assert_eq!(data(&none, "bench"), (2, false, false, "auto", vec![]));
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
        assert_eq!(data(&with, "release"), (2, false, false, "auto", vec![]));
        let with = config("[profile.debug]\nopt-level = 1\nbackend = \"llvm\"\n");

        assert_eq!(data(&with, "debug"), (1, true, true, "llvm", vec![]));
        // bench starts from the resolved release, so `[profile.release]` reaches it.
        let with = config("[profile.release]\nopt-level = 3\n");

        assert_eq!(data(&with, "bench"), (3, false, false, "auto", vec![]));
    }

    #[test]
    fn a_custom_profile_starts_from_debug_or_what_it_inherits() {
        let with = config(
            "[profile.fast-debug]\nopt-level = 1\n\
             [profile.lto]\ninherits = \"release\"\nopt-level = 3\njaic-flags = [\"-no_inline\"]\n\
             [profile.lto-checked]\ninherits = \"lto\"\nruntime-checks = true\n",
        );

        let no_inline = vec!["-no_inline".to_string()];

        assert_eq!(data(&with, "fast-debug"), (1, true, true, "auto", vec![]));
        assert_eq!(
            data(&with, "lto"),
            (3, false, true, "auto", no_inline.clone())
        );
        let checked = resolve(&with, "lto-checked").unwrap();

        assert_eq!(checked.name, "lto-checked");
        assert_eq!(checked.opt_level.from, Origin::File("lto".into()));
        assert_eq!(
            data(&with, "lto-checked"),
            (3, true, true, "auto", no_inline)
        );
        // An empty list clears the inherited flags.
        let with = config(
            "[profile.a]\njaic-flags = [\"-no_inline\"]\n[profile.b]\ninherits = \"a\"\njaic-flags = []\n",
        );

        assert!(data(&with, "b").4.is_empty());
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
             strip = false                # built-in release\n\
             backend = \"auto\"             # built-in release\n\
             jaic-flags = [\"-no_inline\"]  # [profile.ci]\n\
             # jaic flags: -build_settings 'profile = \"ci\", opt-level = 2, runtime-checks = false, debug-info = true, backend = \"auto\", jaic-flags = [\"-no_inline\"]' -no_inline\n"
        );
    }

    #[test]
    fn data_reads_back_what_it_writes() {
        let with = config(
            "[profile.ci]\ninherits = \"release\"\nbackend = \"llvm\"\njaic-flags = [\"-no_inline\", \"a \\\"b\\\"\"]\n",
        );
        let mut data = resolve(&with, "ci").unwrap().data();

        data.output_path = Some("/p/target/out/host/ci".into());
        data.intermediate_path = Some("C:\\cache".into());
        assert_eq!(Data::parse(&data.to_flag()).unwrap(), data);
        assert!(data.changes_settings());
        assert!(!resolve(&with, "debug").unwrap().data().changes_settings());
        // Keys left out are debug's.
        assert_eq!(
            Data::parse("{ profile = \"x\" }").unwrap(),
            Data {
                profile: "x".into(),
                ..resolve(&Config::default(), "debug").unwrap().data()
            }
        );
    }

    #[test]
    fn malformed_data_says_what_is_wrong() {
        let error = |text: &str| Data::parse(text).unwrap_err();

        assert!(error("release").contains("takes a TOML inline table"));
        assert_eq!(
            Data::parse("{ opt-level = 2 }").unwrap(),
            Data {
                opt_level: OptLevel(2),
                ..Data::base()
            }
        );
        assert!(
            error("{ profile = \"x\", opt-level = 9 }").contains("opt-level must be 0, 1, 2 or 3")
        );
        assert!(
            error("{ profile = \"x\", inherits = \"release\" }")
                .contains("unknown field `inherits`")
        );
        assert!(error("{ profile = \"x\", backend = \"gcc\" }").contains("unknown variant `gcc`"));
    }
}
