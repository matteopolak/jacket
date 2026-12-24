//! Which of the programs a build makes `jacket run` starts: the only one, or the one
//! `--bin NAME` names. `jacket` chooses among what a build wrote, and `jaic`, under
//! `jacket run -interp`, among what a build file builds.
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// `jaic_args` without jacket's `--bin NAME` or `--bin=NAME`, and the name. Arguments after `--`
/// are the program's and are left alone.
///
/// # Errors
///
/// `--bin` without a name.
pub fn take(jaic_args: &[OsString]) -> Result<(Vec<OsString>, Option<String>), String> {
    let mut rest = Vec::with_capacity(jaic_args.len());
    let mut name = None;
    let mut args = jaic_args.iter();

    while let Some(arg) = args.next() {
        let text = arg.to_str().unwrap_or("");

        if text == "--" {
            rest.push(arg.clone());
            rest.extend(args.cloned());

            break;
        }

        let value = match text.split_once('=') {
            Some(("--bin", value)) => Some(value),
            _ if text == "--bin" => Some(
                args.next()
                    .and_then(|v| v.to_str())
                    .filter(|v| !v.starts_with('-'))
                    .unwrap_or(""),
            ),
            _ => None,
        };

        match value {
            Some("") => return Err("`--bin` needs a program name".to_string()),
            Some(value) => name = Some(value.to_string()),
            None => rest.push(arg.clone()),
        }
    }

    Ok((rest, name))
}

/// The program's name as `--bin` takes it: the file name without `.exe` or `.wasm`.
pub fn name_of(exe: &Path) -> String {
    let name = match exe.extension().and_then(OsStr::to_str) {
        Some("exe" | "wasm") => exe.file_stem(),
        _ => exe.file_name(),
    };

    name.unwrap_or_default().to_string_lossy().into_owned()
}

/// The program to start out of `written`. `command` is the `jacket run` line as typed, which the
/// error repeats with `--bin` for each choice, and `shown` spells a path for a message.
///
/// # Errors
///
/// Several programs and no `bin`, or a `bin` that names none of them.
pub fn choose(
    mut written: Vec<PathBuf>,
    bin: Option<&str>,
    command: &[OsString],
    shown: impl Fn(&Path) -> String,
) -> Result<PathBuf, String> {
    // A name two programs share picks neither: those are named by their paths.
    let spelled: Vec<String> = written
        .iter()
        .map(|exe| {
            let name = name_of(exe);

            if written
                .iter()
                .filter(|other| name_of(other) == name)
                .count()
                == 1
            {
                name
            } else {
                shown(exe)
            }
        })
        .collect();

    let Some(bin) = bin else {
        if written.len() == 1 {
            return Ok(written.remove(0));
        }

        let lines: String = spelled
            .iter()
            .map(|name| format!("\n      {}", with_bin(command, name)))
            .collect();

        return Err(format!(
            "the build wrote several programs, so `jacket run` does not choose one\nhelp: run one of them:{lines}"
        ));
    };

    match spelled.iter().position(|name| name == bin) {
        Some(i) => Ok(written.swap_remove(i)),
        None => Err(format!(
            "the build wrote no program named `{bin}`\nnote: it wrote {}",
            spelled.join(", ")
        )),
    }
}

/// `command` with `--bin name` in place of any `--bin` it has, before its `--`.
fn with_bin(command: &[OsString], name: &str) -> String {
    let (kept, _) = take(command).unwrap_or_else(|_| (command.to_vec(), None));
    let end = kept.iter().position(|a| a == "--").unwrap_or(kept.len());
    let mut words: Vec<String> = kept.iter().map(|a| word(&a.to_string_lossy())).collect();

    words.splice(end..end, ["--bin".to_string(), word(name)]);
    words.join(" ")
}

/// `text` as one shell word.
fn word(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./=:+,@%\\".contains(c));

    if plain {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn bin_is_jackets_and_stops_at_the_programs_arguments() {
        assert_eq!(
            take(&os(&["--bin", "a", "m.jai", "--", "--bin", "b"])).unwrap(),
            (os(&["m.jai", "--", "--bin", "b"]), Some("a".to_string()))
        );
        assert!(take(&os(&["--bin"])).is_err());
        assert!(take(&os(&["--bin", "--", "x"])).is_err());
    }

    #[test]
    fn programs_that_share_a_name_are_chosen_by_path() {
        let shown = |path: &Path| path.strip_prefix("/p").unwrap().display().to_string();
        let written = vec![PathBuf::from("/p/a/tool"), PathBuf::from("/p/b/tool")];
        let error = choose(
            written.clone(),
            None,
            &os(&["jacket", "run", "--", "x y"]),
            shown,
        )
        .unwrap_err();

        assert!(
            error.contains("jacket run --bin a/tool -- 'x y'"),
            "{error}"
        );
        assert!(choose(written.clone(), Some("tool"), &[], shown).is_err());
        assert_eq!(
            choose(written, Some("b/tool"), &[], shown).unwrap(),
            Path::new("/p/b/tool")
        );
    }
}
