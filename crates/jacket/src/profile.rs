//! `--profile NAME`, `--release` and `--print-profile` on `jacket build`, `check` and `run`:
//! jacket's own flags among jaic's, taken out before jaic sees the command line. The settings
//! are `jacket_config::profile`'s; `docs/tools/build-profiles.md` describes them.
use std::ffi::OsString;

use jacket_config::Config;
use jacket_config::profile::{self, Resolved};

/// The profile a command builds with, and whether it only prints it.
pub(crate) struct Selected {
    /// The resolved settings; `resolved.name` names the build folder.
    pub resolved: Resolved,
    /// `--print-profile`: print the settings instead of building.
    pub print: bool,
}

/// Profile `name` of `config` (of no `jacket.toml` when there is none).
pub(crate) fn resolve(config: Option<&Config>, name: &str) -> Result<Resolved, String> {
    let empty = Config::default();

    profile::resolve(config.unwrap_or(&empty), name)
}

/// The built-in `debug`, for tests that need a profile.
#[cfg(test)]
pub(crate) fn debug() -> Resolved {
    resolve(None, profile::DEFAULT).expect("`debug` is built in")
}

/// The name `--profile`/`--release` chose: one of the two, or `default` when neither is given.
pub(crate) fn chosen<'a>(
    profile: Option<&'a str>,
    release: bool,
    default: &'a str,
) -> Result<&'a str, String> {
    match (profile, release) {
        (Some(name), true) if name != "release" => Err(format!(
            "`--release` is `--profile release`, so it cannot go with `--profile {name}`"
        )),
        (Some(name), _) => Ok(name),
        (None, true) => Ok("release"),
        (None, false) => Ok(default),
    }
}

/// jaic's `args` without jacket's profile flags, and the profile they select (`debug` when none
/// is). Only the flags before the metaprogram's `-` or the program's `--` are read.
pub(crate) fn take(
    args: &[OsString],
    config: Option<&Config>,
) -> Result<(Vec<OsString>, Selected), String> {
    let end = args
        .iter()
        .position(|a| a == "-" || a == "--")
        .unwrap_or(args.len());
    let mut rest = Vec::with_capacity(args.len());
    let mut name: Option<String> = None;
    let mut release = false;
    let mut print = false;
    let mut index = 0;

    while index < end {
        let arg = args[index].to_str().unwrap_or("");

        index += 1;

        match arg.split_once('=') {
            Some(("--profile", value)) => name = Some(value.to_string()),
            _ if arg == "--profile" => {
                let value = args
                    .get(index)
                    .filter(|_| index < end)
                    .and_then(|v| v.to_str())
                    .filter(|v| !v.starts_with('-'))
                    .ok_or("`--profile` needs a profile name")?;

                name = Some(value.to_string());
                index += 1;
            }
            _ if arg == "--release" => release = true,
            _ if arg == "--print-profile" => print = true,
            // jaic's `-timings`, in the spelling jacket's own flags use.
            _ if arg == "--timings" => rest.push("-timings".into()),
            _ => rest.push(args[index - 1].clone()),
        }
    }

    let flags: Vec<&str> = rest.iter().filter_map(|a| a.to_str()).collect();
    let name = chosen(name.as_deref(), release, profile::DEFAULT)?;
    let resolved = with_flags(resolve(config, name)?, &flags);

    rest.extend(args[end..].iter().cloned());

    Ok((
        rest,
        Selected {
            resolved,
            print,
        },
    ))
}

/// `resolved` with what its own `jaic-flags`, then the command line's jaic `flags`, choose in place
/// of its settings, as jaic reads them: the settings jacket passes and `--print-profile` shows.
pub(crate) fn with_flags(resolved: Resolved, flags: &[&str]) -> Resolved {
    let own = resolved.jaic_flags.value.clone();
    let from = resolved.jaic_flags.from.clone();

    resolved
        .with_flags(&own, &from)
        .with_flags(flags, &profile::Origin::CommandLine)
}

/// The profile `jacket test` (`bench` when `bench`) builds with. A name with only a
/// `[test.profile.NAME]` is also a build profile, with `debug`'s settings.
pub(crate) fn for_tests(
    profile: Option<&str>,
    release: bool,
    bench: bool,
    config: Option<&Config>,
) -> Result<Resolved, String> {
    let name = chosen(
        profile,
        release,
        if bench {
            "bench"
        } else {
            profile::DEFAULT
        },
    )?;
    let empty = Config::default();
    let config = config.unwrap_or(&empty);

    let mut known = profile::names(config);

    if known.contains(&name) {
        return profile::resolve(config, name);
    }

    if !config.test.profile.contains_key(name) {
        known.extend(config.test.profile.keys().map(String::as_str));
        return Err(profile::unknown_name(name, &known));
    }

    let mut resolved = profile::resolve(config, profile::DEFAULT)?;

    resolved.name = name.to_string();
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn taken(
        args: &[&str],
        config: Option<&Config>,
    ) -> Result<(Vec<OsString>, String, bool), String> {
        take(&os(args), config).map(|(rest, s)| (rest, s.resolved.name, s.print))
    }

    #[test]
    fn the_profile_flags_are_jackets_and_jaic_never_sees_them() {
        assert_eq!(
            taken(&["main.jai", "-x64"], None).unwrap(),
            (os(&["main.jai", "-x64"]), "debug".into(), false)
        );
        assert_eq!(
            taken(&["--release", "main.jai"], None).unwrap(),
            (os(&["main.jai"]), "release".into(), false)
        );
        assert_eq!(
            taken(&["--profile", "bench", "--print-profile"], None).unwrap(),
            (os(&[]), "bench".into(), true)
        );
        assert_eq!(
            taken(&["--profile=release", "--release"], None).unwrap().1,
            "release"
        );
        // jaic's own single-dash `-profile`, and anything after `-` or `--`, is left alone.
        assert_eq!(
            taken(
                &["m.jai", "-profile", "-", "--release", "--", "--profile"],
                None
            )
            .unwrap(),
            (
                os(&["m.jai", "-profile", "-", "--release", "--", "--profile"]),
                "debug".into(),
                false
            )
        );
    }

    #[test]
    fn timings_is_jaics_timing_flag() {
        assert_eq!(
            taken(&["--timings", "main.jai", "--", "--timings"], None)
                .unwrap()
                .0,
            os(&["-timings", "main.jai", "--", "--timings"])
        );
    }

    #[test]
    fn tests_build_with_debug_and_benchmarks_with_bench() {
        let config = jacket_config::parse(
            "[test.profile.ci]\nretries = 2\n[profile.release]\nopt-level = 3\n",
        )
        .unwrap();
        let name = |profile, release, bench| {
            for_tests(profile, release, bench, Some(&config)).map(|r| r.name)
        };

        assert_eq!(name(None, false, false).unwrap(), "debug");
        assert_eq!(name(None, false, true).unwrap(), "bench");
        assert_eq!(name(None, true, true).unwrap(), "release");
        // A test-only profile builds as debug does.
        let ci = for_tests(Some("ci"), false, false, Some(&config)).unwrap();

        assert_eq!(ci.name, "ci");
        assert!(!ci.data().changes_settings());
        assert_eq!(
            name(Some("cii"), false, false).unwrap_err(),
            "no profile `cii`\nhelp: did you mean `ci`?"
        );
    }

    #[test]
    fn a_bad_selection_says_what_is_wrong() {
        let config = jacket_config::parse("[profile.ci]\nopt-level = 1\n").unwrap();

        assert_eq!(taken(&["--profile", "ci"], Some(&config)).unwrap().1, "ci");
        assert_eq!(
            taken(&["--profile", "cj"], Some(&config)).unwrap_err(),
            "no profile `cj`\nhelp: did you mean `ci`?"
        );
        assert_eq!(
            taken(&["--profile"], None).unwrap_err(),
            "`--profile` needs a profile name"
        );
        assert_eq!(
            taken(&["--profile", "--release"], None).unwrap_err(),
            "`--profile` needs a profile name"
        );
        assert!(
            taken(&["--release", "--profile", "ci"], Some(&config))
                .unwrap_err()
                .starts_with("`--release` is `--profile release`")
        );
    }
}
