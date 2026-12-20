//! The machine's tools, found by `jaic-toolchain`, as commands to run.
use std::process::Command;

use jaic::target::Target;
use jaic_toolchain::linker::host_target;
use jaic_toolchain::{Found, Lookup, System};

static SYSTEM: System = System;

/// This machine, for the lookups that take a [`jaic_toolchain::Host`].
#[cfg(target_os = "macos")]
pub(crate) fn system() -> &'static System {
    &SYSTEM
}

/// The lookup over this machine. The LLVM installs are searched only when an LLVM program is;
/// an `LLVM_PREFIX` (or `llvm-sys` variable) that names no install is an error first.
pub(crate) fn lookup() -> Result<Lookup<'static>, String> {
    jacket_config::llvm::check_configured()?;
    Ok(Lookup::new(&SYSTEM)
        .with_llvm_bins(|| jacket_config::llvm::bin_dirs(crate::BAKED_LLVM_PREFIX)))
}

/// A command that starts `found` with the arguments and variables its lookup chose.
pub(crate) fn command(found: &Found) -> Command {
    let mut command = Command::new(&found.program);

    command.args(&found.args).envs(found.env.iter().cloned());
    command
}

/// Prints the status line for a tool a build uses (`Linker`, `Sysroot`, `Builtins`): always for a
/// cross or bare-metal build, and for a host build with `-verbose`.
///
/// ```text
///       Linker /opt/homebrew/bin/ld.lld 21.1.8
/// ```
pub(crate) fn report(verb: &str, found: &Found, lookup: &Lookup, target: Option<Target>) {
    let cross = target.is_some_and(|target| target != host_target(lookup.host));

    let text = if verb == "Linker" {
        linker_text(found, lookup)
    } else {
        found.describe(lookup)
    };

    jaic::progress::tool(verb, &text, cross);

    if let Some(sysroot) = &found.sysroot {
        jaic::progress::tool("Sysroot", &sysroot.describe(lookup), cross);
    }
}

/// The linker as a status line names it: the one that runs, then the driver that starts it
/// (`ld 1167.5 (Apple) via cc 21.0.0`), then how it was chosen. Programs that do not say fall
/// back to [`Found::describe`].
fn linker_text(found: &Found, lookup: &Lookup) -> String {
    let Some(note) = linker_note_cached(found, lookup) else {
        return found.describe(lookup);
    };

    match found.origin.label() {
        Some(label) => format!("{note} ({label})"),
        None => note,
    }
}

/// How many remembered linkers the cache file keeps.
const REMEMBERED: usize = 64;

/// The note for `found`, from the cache file beside the toolchains when this program (same
/// path, arguments, size and modification time) has been asked before: asking runs the program
/// twice, and a build should not.
fn linker_note_cached(found: &Found, lookup: &Lookup) -> Option<String> {
    let key = cache_key(found)?;
    let file = lookup
        .host
        .cache_root()
        .map(|root| root.join("jacket").join("linker-notes"));

    if let Some(text) = file
        .as_ref()
        .and_then(|file| std::fs::read_to_string(file).ok())
        && let Some(note) = remembered(&text, &key)
    {
        return Some(note.to_string());
    }

    let note = found.linker_note(lookup)?;

    if let Some(file) = file {
        let before = std::fs::read_to_string(&file).unwrap_or_default();

        // A cache that cannot be written only costs the next build the two runs.
        let _ = file
            .parent()
            .map(std::fs::create_dir_all)
            .transpose()
            .and_then(|_| std::fs::write(&file, remember(&before, &key, &note)));
    }

    Some(note)
}

/// What identifies a linker program: where it is, how the driver is started, and which build of
/// it is there.
fn cache_key(found: &Found) -> Option<String> {
    let meta = std::fs::metadata(&found.program).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let args: Vec<String> = found
        .args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    Some(format!(
        "{}|{}|{}|{modified}",
        found.program.display(),
        args.join(" "),
        meta.len()
    ))
}

/// The note stored for `key` in the cache file's `text`: one `key<TAB>note` per line.
///
/// ```text
/// remembered("/usr/bin/cc||1|2\tld 1 via cc\n", "/usr/bin/cc||1|2") == Some("ld 1 via cc")
/// ```
fn remembered<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(known, _)| *known == key)
        .map(|(_, note)| note)
}

/// The cache file's text with `note` stored for `key`: the newest [`REMEMBERED`] linkers.
fn remember(text: &str, key: &str, note: &str) -> String {
    let mut lines: Vec<&str> = text
        .lines()
        .filter(|line| line.split_once('\t').is_some_and(|(known, _)| known != key))
        .collect();
    let added = format!("{key}\t{note}");

    lines.push(&added);

    let skip = lines.len().saturating_sub(REMEMBERED);

    lines[skip..].join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remembered_linker_is_found_by_its_key_and_replaced_by_a_newer_note() {
        let text = remember("", "/usr/bin/cc||10|5", "ld 1167.5 (Apple) via cc 21.0.0");

        assert_eq!(
            remembered(&text, "/usr/bin/cc||10|5"),
            Some("ld 1167.5 (Apple) via cc 21.0.0")
        );
        assert_eq!(remembered(&text, "/usr/bin/cc||10|6"), None);

        let text = remember(&text, "/usr/bin/cc||10|5", "lld 21.1 via cc");

        assert_eq!(text.lines().count(), 1);
        assert_eq!(
            remembered(&text, "/usr/bin/cc||10|5"),
            Some("lld 21.1 via cc")
        );
    }

    #[test]
    fn the_cache_keeps_the_newest_linkers() {
        let mut text = String::new();

        for n in 0..REMEMBERED + 5 {
            text = remember(&text, &format!("cc{n}"), "note");
        }

        assert_eq!(text.lines().count(), REMEMBERED);
        assert_eq!(remembered(&text, "cc0"), None);
        assert_eq!(
            remembered(&text, &format!("cc{}", REMEMBERED + 4)),
            Some("note")
        );
    }
}
