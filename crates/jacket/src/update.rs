//! The update notice: looks for a newer release in the background and says so once a day. See
//! `docs/tools/update-notice.md`; the cache file and the rules for when to look and when to speak
//! are `jacket_config::update`, shared with `jailsp`.
//!
//! [`begin`] runs before a command. It reads the cache, starts `jacket internal-update-check`
//! detached when the cache is old (the command never waits for the network), and keeps the
//! notice, when one is due, for [`show`] after the command ends. A command that would replace
//! this process with a tool waits for it instead while a notice is pending ([`pending`]).
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;

use jacket_config::update::{self, Notice, State};

/// The notice that [`show`] prints, and the cache file it is recorded in.
static PENDING: Mutex<Option<(PathBuf, Notice)>> = Mutex::new(None);

/// Whether `command` never checks: `upgrade` (it looks itself), what jacket starts for itself, the
/// language server (which has its own notice), and `completions`, whose output a shell evaluates.
fn skipped(command: Option<&str>) -> bool {
    matches!(
        command,
        Some(
            "upgrade"
                | "internal-empty-trash"
                | "internal-update-check"
                | "lsp"
                | "jailsp"
                | "completions"
                | "debugger"
        )
    )
}

/// Looks at the cache for the command `args` start, before it runs.
pub(crate) fn begin(args: &[OsString]) {
    if skipped(args.first().and_then(|a| a.to_str()))
        || update::disabled_here()
        || !std::io::stderr().is_terminal()
    {
        return;
    }

    let Ok(path) = update::cache_file() else {
        return;
    };
    let start = || {
        // A failure to start is the same as a failed lookup: the next command tries again.
        let _ = crate::tools::spawn_detached(&["internal-update-check".into()]);
    };
    let notice = decide(&path, update::now(), env!("CARGO_PKG_VERSION"), &start);

    *PENDING.lock().unwrap() = notice.map(|notice| (path, notice));
}

/// What the cache at `path` asks for at `now`: `start` is called when it is old, and a notice
/// comes back when a newer release is known and the notice is due.
fn decide(path: &Path, now: u64, current: &str, start: &dyn Fn()) -> Option<Notice> {
    let plan = update::plan(&State::read(path), current, now, true);

    if plan.refresh {
        start();
    }

    plan.notice
}

/// Whether a notice waits to be shown.
#[cfg(unix)]
pub(crate) fn pending() -> bool {
    PENDING.lock().unwrap().is_some()
}

/// Prints the pending notice, once, and records that it was shown.
pub(crate) fn show() {
    let Some((path, notice)) = PENDING.lock().unwrap().take() else {
        return;
    };

    eprintln!("{}", line(&notice, crate::status::Style::stderr().look()));
    record_shown(&path, &notice.version, update::now());
}

/// The notice as an info row: "  update     jacket 0.43.0 is available (you have 0.42.0); run
/// `jacket upgrade`".
fn line(notice: &Notice, look: jaic::progress::Look) -> String {
    look.row("update", &notice.text, jaic::progress::view::NARROW)
}

fn record_shown(path: &Path, version: &str, now: u64) {
    let mut state = State::read(path);

    state.record_shown(version, now);
    // Showing the notice is not worth a message when the cache cannot be written.
    let _ = state.write(path);
}

/// `jacket internal-update-check`: asks GitHub for the latest release and records the answer.
pub(crate) fn check() -> ExitCode {
    if update::disabled_here() {
        return ExitCode::SUCCESS;
    }

    if let Ok(path) = update::cache_file() {
        refresh(&path, update::now(), &crate::upgrade::latest_version_online);
    }

    ExitCode::SUCCESS
}

/// Records the answer of `lookup` in the cache at `path`. A failed lookup is recorded too, as the
/// time it was tried, and says nothing: the next try is after the interval.
fn refresh(path: &Path, now: u64, lookup: &dyn Fn() -> Result<String, String>) {
    let latest = lookup().ok();
    // Read after the lookup, which takes seconds, so a notice shown meanwhile is kept.
    let mut state = State::read(path);

    state.record_check(latest.as_deref(), now);
    let _ = state.write(path);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use jaic::progress::Look;

    use super::*;

    const NOW: u64 = 100_000_000;

    fn cache(name: &str, state: &State) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jacket-notice-{}-{name}", std::process::id()));
        let path = dir.join("update-check");

        state.write(&path).unwrap();
        path
    }

    fn known(latest: &str, checked: u64) -> State {
        State {
            latest: Some(latest.into()),
            checked,
            shown: None,
        }
    }

    #[test]
    fn an_old_cache_starts_one_lookup_and_a_fresh_one_none() {
        let started = Cell::new(0);
        let start = || started.set(started.get() + 1);
        let old = cache("old", &known("0.42.0", NOW - 7 * 3600));
        let fresh = cache("fresh", &known("0.42.0", NOW - 3600));

        decide(&old, NOW, "0.42.0", &start);
        assert_eq!(started.get(), 1);
        decide(&fresh, NOW, "0.42.0", &start);
        assert_eq!(started.get(), 1);
        // No file at all is an old cache.
        decide(&old.with_file_name("none"), NOW, "0.42.0", &start);
        assert_eq!(started.get(), 2);
    }

    #[test]
    fn a_newer_release_gives_the_notice_once_a_day() {
        let path = cache("daily", &known("0.43.0", NOW - 3600));
        let nothing = || {};
        let notice = decide(&path, NOW, "0.42.0", &nothing).expect("a newer release");

        assert_eq!(
            line(&notice, Look::new(false, true)),
            "  update     jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`"
        );
        record_shown(&path, &notice.version, NOW);
        assert_eq!(decide(&path, NOW + 3600, "0.42.0", &nothing), None);
        assert!(decide(&path, NOW + 25 * 3600, "0.42.0", &nothing).is_some());
        assert_eq!(decide(&path, NOW, "0.43.0", &nothing), None);
    }

    #[test]
    fn the_label_is_dim_like_the_other_rows() {
        let notice = Notice {
            version: "0.43.0".into(),
            text: "t".into(),
        };

        assert_eq!(
            line(&notice, Look::new(true, true)),
            "  \x1b[2mupdate    \x1b[0m t"
        );
    }

    #[test]
    fn a_lookup_is_recorded_and_a_failed_one_is_silent_and_retried_later() {
        let path = cache("lookup", &known("0.42.0", 1));

        refresh(&path, NOW, &|| Ok("0.43.0".into()));
        assert_eq!(State::read(&path), known("0.43.0", NOW));

        // Offline: the release known stays, and the lookup is not asked again at once.
        refresh(&path, NOW + 60, &|| Err("could not fetch".into()));
        assert_eq!(State::read(&path), known("0.43.0", NOW + 60));
        assert!(!update::plan(&State::read(&path), "0.43.0", NOW + 120, true).refresh);
    }

    #[test]
    fn a_lookup_keeps_when_the_notice_was_shown() {
        let mut state = known("0.43.0", 1);

        state.record_shown("0.43.0", 50);
        let path = cache("keeps", &state);

        refresh(&path, NOW, &|| Ok("0.43.0".into()));
        assert_eq!(State::read(&path).shown, Some(("0.43.0".into(), 50)));
    }

    #[test]
    fn these_commands_do_not_check() {
        for command in ["upgrade", "internal-update-check", "lsp", "completions"] {
            assert!(skipped(Some(command)), "{command}");
        }

        for command in ["build", "run", "test", "dep", "fmt"] {
            assert!(!skipped(Some(command)), "{command}");
        }
    }
}
