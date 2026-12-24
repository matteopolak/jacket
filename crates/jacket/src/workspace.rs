//! `-p/--package`: run a command from one member of a workspace.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use jacket_config::{Disk, Loaded};

/// The commands that run in a project and so take `-p/--package`.
const PACKAGE_COMMANDS: [&str; 9] = [
    "build", "check", "run", "watch", "lint", "fmt", "test", "bench", "doc",
];

/// The compiler's own flags that start with `-p`, which are not `-pNAME`.
const COMPILER_P_FLAGS: [&str; 8] = [
    "-package_import_dir",
    "-parse_threads",
    "-pinned_binding",
    "-plug",
    "-print_stdlib",
    "-profile",
    "-profile_ops",
    "-profile_runs",
];

/// The value of a `-p`/`--package` argument written as one word (`--package=Foo`, `-pFoo`).
fn attached(text: &str) -> Option<&str> {
    text.strip_prefix("--package=").or_else(|| {
        text.strip_prefix("-p")
            .filter(|v| !v.is_empty() && !v.starts_with('-'))
            .filter(|_| !COMPILER_P_FLAGS.contains(&text))
    })
}

/// `args` without the `-p NAME`, `-pNAME`, `--package NAME` or `--package=NAME` that comes before
/// any `--` or metaprogram `-`, and the name. Only commands that run in a project take it; every other argument
/// reaches the command (and the tools behind it) unchanged.
pub(crate) fn take_package(args: Vec<OsString>) -> Result<(Vec<OsString>, Option<String>), String> {
    if !args
        .first()
        .and_then(|a| a.to_str())
        .is_some_and(|command| PACKAGE_COMMANDS.contains(&command))
    {
        return Ok((args, None));
    }

    let mut kept = Vec::new();
    let mut name: Option<String> = None;
    let mut rest = args.into_iter();

    // This ends with the arguments, or at `--` or `-`, whose rest is not ours to read.
    while let Some(arg) = rest.next() {
        let text = arg.to_string_lossy().into_owned();

        if text == "--" || text == "-" {
            kept.push(arg);
            break;
        }

        let value = if text == "-p" || text == "--package" {
            Some(rest_value(&mut rest, &text)?)
        } else {
            attached(&text).map(str::to_string)
        };

        match value {
            Some(value) => {
                if name.replace(value).is_some() {
                    return Err("`--package` was given twice".into());
                }
            }
            None => kept.push(arg),
        }
    }

    kept.extend(rest);
    Ok((kept, name))
}

fn rest_value(rest: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<String, String> {
    rest.next()
        .map(|v| v.to_string_lossy().into_owned())
        .ok_or_else(|| format!("`{flag}` needs a package name"))
}

/// The commands that run once per member when given at a workspace's root.
const PER_MEMBER: [&str; 4] = ["test", "bench", "lint", "fmt"];

/// At the root of a workspace, runs `args` (a command and its flags, no paths) once in each
/// member's folder, so each member builds with its own settings and dependencies. Returns the
/// first failing status, or success; `None` when this is not such a case and the command runs
/// here as usual.
pub(crate) fn fan_out(args: &[OsString], cwd: &Path) -> Option<ExitCode> {
    let command = args.first()?.to_str()?;

    if !PER_MEMBER.contains(&command)
        || args[1..]
            .iter()
            .any(|a| !a.to_string_lossy().starts_with('-'))
    {
        return None;
    }

    let loaded = jacket_config::load(&Disk, cwd).ok().flatten()?;

    if loaded.dir() != cwd || loaded.config.workspace.members.is_empty() {
        return None;
    }

    let members = match jacket_config::workspace::members(&Disk, cwd) {
        Ok(members) => members,
        Err(error) => return Some(crate::commands::fail(error)),
    };
    let Ok(exe) = std::env::current_exe() else {
        return Some(crate::commands::fail("cannot find the jacket executable"));
    };
    let mut code = 0u8;

    for member in members {
        eprintln!(
            "{}",
            crate::status::Style::stderr().look().header(
                &member.name,
                &format!(
                    "{command} · {}",
                    jacket_config::slashed(member.dir.strip_prefix(cwd).unwrap_or(&member.dir))
                )
            )
        );
        let status = std::process::Command::new(&exe)
            .args(args)
            .current_dir(&member.dir)
            .status();
        let this = match status {
            Ok(status) => u8::try_from(status.code().unwrap_or(2)).unwrap_or(2),
            Err(error) => {
                crate::status::error(format_args!("cannot run {}: {error}", exe.display()));
                2
            }
        };

        if code == 0 {
            code = this;
        }
    }

    Some(ExitCode::from(code))
}

/// The arguments for `jaifmt` in a workspace member that inherits `[format]` settings. `jaifmt`
/// reads only the member's own `jacket.toml`, so the merged settings are handed to it as
/// `--set`. A member that inherits nothing, or whose command line already names settings, is
/// left to `jaifmt`.
pub(crate) fn fmt_args(args: &[OsString], loaded: Option<&Loaded>) -> Vec<OsString> {
    let Some(loaded) = loaded.filter(|l| l.workspace_root.is_some()) else {
        return args.to_vec();
    };
    let own = std::fs::read_to_string(loaded.file())
        .ok()
        .and_then(|text| jacket_config::parse(&text).ok())
        .map(|config| config.format);
    let named = args.iter().any(|a| {
        let a = a.to_string_lossy();

        a == "--no-config" || a == "--config" || a == "--set" || a.starts_with("--set=")
    });

    if named || own.as_ref() == Some(&loaded.config.format) {
        return args.to_vec();
    }

    if !loaded.config.format.ignore.is_empty() {
        crate::status::warning(
            "`[format] ignore` is not applied to a workspace member that inherits `[workspace.format]`",
        );
    }

    let mut out = vec![OsString::from("--no-config")];

    for (name, value) in loaded.config.format.resolved() {
        out.push("--set".into());
        out.push(format!("{name}={value}").into());
    }

    out.extend(args.iter().cloned());
    out
}

/// The folder of the member named `name` of the workspace that `cwd` is in (its root, or one
/// of its members). The member's path from the root names it too.
pub(crate) fn member_dir(cwd: &Path, name: &str) -> Result<PathBuf, String> {
    let Some(location) = jacket_config::locate(&Disk, cwd) else {
        return Err("`--package` needs a workspace, and there is no jacket.toml here".into());
    };
    let root =
        match jacket_config::workspace::root_of(&Disk, &location.dir).map_err(|e| e.to_string())? {
            Some((root, _)) => root,
            None => location.dir,
        };
    let members = jacket_config::workspace::members(&Disk, &root).map_err(|e| e.to_string())?;

    if members.is_empty() {
        return Err(format!(
            "`--package` needs a workspace, and {} has no `[workspace] members`",
            root.join(jacket_config::FILE_NAME).display()
        ));
    }

    let relative = |dir: &Path| jacket_config::slashed(dir.strip_prefix(&root).unwrap_or(dir));

    members
        .iter()
        .find(|m| m.name == name || relative(&m.dir) == name)
        .map(|m| m.dir.clone())
        .ok_or_else(|| {
            format!(
                "no package `{name}` in the workspace at {}\nhelp: its packages are {}",
                root.display(),
                members
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_package_flag_is_taken_in_every_spelling() {
        for given in [
            &["lint", "-p", "Foo", "x"][..],
            &["lint", "--package", "Foo", "x"],
            &["lint", "--package=Foo", "x"],
            &["lint", "-pFoo", "x"],
        ] {
            let (rest, name) = take_package(args(given)).unwrap();

            assert_eq!(name.as_deref(), Some("Foo"), "{given:?}");
            assert_eq!(rest, args(&["lint", "x"]), "{given:?}");
        }
    }

    #[test]
    fn jaic_flags_and_metaprogram_arguments_are_not_the_package_flag() {
        for given in [
            &["build", "m.jai", "-plug", "X"][..],
            &["run", "-profile"],
            &["build", "-profile_runs"],
            &["check", "-parse_threads", "4"],
            &["build", "-pinned_binding", "a=b"],
            &["build", "-package_import_dir", "a=b"],
            &["run", "m.jai", "-", "-prod", "-p", "x"],
        ] {
            let (rest, name) = take_package(args(given)).unwrap();

            assert_eq!((rest, name), (args(given), None), "{given:?}");
        }
    }

    #[test]
    fn what_follows_a_double_dash_and_other_commands_are_left_alone() {
        let (rest, name) = take_package(args(&["run", "--", "-p", "x"])).unwrap();

        assert_eq!((rest, name), (args(&["run", "--", "-p", "x"]), None));
        let (rest, name) = take_package(args(&["jaic", "-p", "x"])).unwrap();

        assert_eq!((rest, name), (args(&["jaic", "-p", "x"]), None));
        assert!(take_package(args(&["lint", "-p"])).is_err());
        assert!(take_package(args(&["lint", "-p", "a", "-p", "b"])).is_err());
    }
}
