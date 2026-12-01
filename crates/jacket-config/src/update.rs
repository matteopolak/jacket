//! The update notice's shared state: the newest release `jacket` last saw, when it looked, and
//! when it last told the user. `jacket` and `jailsp` both read it; only `jacket
//! internal-update-check` (started detached) writes the lookup. See `docs/tools/update-notice.md`.
//!
//! The file is `jacket/update-check` in the user cache folder ([`crate::user_cache_dir`]), a few
//! `key=value` lines. A missing or unreadable file reads as "never looked", so a damaged cache
//! costs one lookup.
//!
//! ```text
//! latest=0.43.0
//! checked=1767225600
//! shown=0.43.0
//! shown_at=1767225700
//! ```
use std::path::{Path, PathBuf};

use crate::env;

/// Seconds after which the cache is looked up again: six hours.
pub const CHECK_INTERVAL: u64 = 6 * 60 * 60;

/// Seconds before the notice for the same version is shown again: one day.
pub const NOTICE_INTERVAL: u64 = 24 * 60 * 60;

/// The cache file, `jacket/update-check` in the user cache folder.
pub fn cache_file() -> Result<PathBuf, String> {
    crate::user_cache_dir().map(|root| root.join("jacket").join("update-check"))
}

/// What the cache file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The newest release the last successful lookup found.
    pub latest: Option<String>,
    /// When the last lookup ended, successful or not (Unix seconds); `0` for never.
    pub checked: u64,
    /// The version the notice was last shown for, and when (Unix seconds).
    pub shown: Option<(String, u64)>,
}

impl State {
    /// Reads the text [`State::render`] writes; anything else in it is ignored.
    pub fn parse(text: &str) -> State {
        let mut state = State::default();
        let mut shown = None;
        let mut shown_at = 0;

        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();

            match key.trim() {
                "latest" if parse_version(value).is_some() => {
                    state.latest = Some(value.to_owned());
                }
                "checked" => state.checked = value.parse().unwrap_or(0),
                "shown" if parse_version(value).is_some() => shown = Some(value.to_owned()),
                "shown_at" => shown_at = value.parse().unwrap_or(0),
                _ => {}
            }
        }

        state.shown = shown.map(|version| (version, shown_at));
        state
    }

    /// The file's text.
    pub fn render(&self) -> String {
        let mut text = String::new();

        if let Some(latest) = &self.latest {
            text.push_str(&format!("latest={latest}\n"));
        }

        text.push_str(&format!("checked={}\n", self.checked));

        if let Some((version, at)) = &self.shown {
            text.push_str(&format!("shown={version}\nshown_at={at}\n"));
        }

        text
    }

    /// The state in `path`; the default when it is missing or unreadable.
    pub fn read(path: &Path) -> State {
        std::fs::read_to_string(path)
            .map(|text| State::parse(&text))
            .unwrap_or_default()
    }

    /// Writes the state to `path`, through a sibling file so a reader never sees half of it.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }

        let temp = path.with_extension(format!("{}.tmp", std::process::id()));

        std::fs::write(&temp, self.render())?;
        std::fs::rename(&temp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&temp);
        })
    }

    /// Records a finished lookup at `now`. A failed one (`None`) keeps what was known, so the
    /// next try comes after the interval instead of with the next command.
    pub fn record_check(&mut self, latest: Option<&str>, now: u64) {
        self.checked = now;

        if let Some(latest) = latest.filter(|v| parse_version(v).is_some()) {
            self.latest = Some(latest.to_owned());
        }
    }

    /// Records that the notice for `version` was shown at `now`.
    pub fn record_shown(&mut self, version: &str, now: u64) {
        self.shown = Some((version.to_owned(), now));
    }
}

/// What to do about the update notice, from the cache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The cache is older than [`CHECK_INTERVAL`]: a lookup should start in the background.
    pub refresh: bool,
    /// A newer release than the running one, when one is known and its notice is due.
    pub notice: Option<Notice>,
}

/// A newer release to tell the user about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub version: String,
    /// The line, without its `note:` label.
    pub text: String,
}

/// Whether the update check is off: `CI` or [`env::NO_UPDATE_CHECK`] is set (non-empty). `env`
/// reads the variables, so tests pass their own.
pub fn disabled(env: impl Fn(&str) -> Option<String>) -> bool {
    [env::CI.name, env::NO_UPDATE_CHECK.name]
        .iter()
        .any(|name| env(name).is_some_and(|value| !value.is_empty()))
}

/// [`disabled`] for the real environment.
pub fn disabled_here() -> bool {
    disabled(env::lookup)
}

/// What `current` should do with `state` at `now`. With `throttle`, a notice shown for the
/// same version within [`NOTICE_INTERVAL`] is not due again (`jacket`); without it the notice is
/// always due (`jailsp`, which shows it once per session).
pub fn plan(state: &State, current: &str, now: u64, throttle: bool) -> Plan {
    // A cache from the future (a clock set back) is looked up again.
    let refresh = state.checked > now || now - state.checked >= CHECK_INTERVAL;
    let notice = state
        .latest
        .as_deref()
        .filter(|latest| is_newer(latest, current))
        .filter(|latest| {
            !throttle
                || !state.shown.as_ref().is_some_and(|(version, at)| {
                    version == latest && *at <= now && now - *at < NOTICE_INTERVAL
                })
        })
        .map(|latest| Notice {
            version: latest.to_owned(),
            text: notice_text(latest, current),
        });

    Plan {
        refresh,
        notice,
    }
}

/// The line after the `note:` label: "jacket 0.43.0 is available (you have 0.42.0); run
/// `jacket upgrade`".
pub fn notice_text(latest: &str, current: &str) -> String {
    format!("jacket {latest} is available (you have {current}); run `jacket upgrade`")
}

/// Whether `latest` is a later release than `current`; `false` when either is not a version.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest.cmp_precedence(&current).is_gt(),
        _ => false,
    }
}

/// `0.43.0` or `v0.43.0` as a semantic version.
pub fn parse_version(text: &str) -> Option<semver::Version> {
    semver::Version::parse(text.trim().trim_start_matches('v')).ok()
}

/// Seconds since the Unix epoch.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3600;

    fn state(latest: &str, checked: u64) -> State {
        State {
            latest: Some(latest.into()),
            checked,
            shown: None,
        }
    }

    #[test]
    fn text_round_trips_and_garbage_reads_as_never_looked() {
        let mut s = state("0.43.0", 100);

        s.record_shown("0.43.0", 200);
        assert_eq!(State::parse(&s.render()), s);
        assert_eq!(
            State::parse("latest=banana\nchecked=x\n\u{0}"),
            State::default()
        );
    }

    #[test]
    fn no_cache_looks_up_and_says_nothing() {
        let plan = plan(&State::default(), "0.42.0", 10_000_000, true);

        assert!(plan.refresh);
        assert_eq!(plan.notice, None);
    }

    #[test]
    fn a_fresh_cache_is_not_looked_up_again_until_the_interval() {
        let s = state("0.42.0", 1_000_000);

        assert!(!plan(&s, "0.42.0", 1_000_000 + 5 * HOUR, true).refresh);
        assert!(plan(&s, "0.42.0", 1_000_000 + 6 * HOUR, true).refresh);
        // A clock set back does not freeze the cache.
        assert!(plan(&s, "0.42.0", 1_000_000 - 1, true).refresh);
    }

    #[test]
    fn only_a_newer_release_is_announced() {
        let now = 2_000_000;

        for (latest, current, announced) in [
            ("0.43.0", "0.42.0", true),
            ("0.42.0", "0.42.0", false),
            ("0.41.0", "0.42.0", false),
            ("0.43.0-rc.1", "0.42.0", true),
            ("0.42.0", "0.42.0-rc.1", true),
        ] {
            let notice = plan(&state(latest, now), current, now, true).notice;

            assert_eq!(notice.is_some(), announced, "{latest} over {current}");
        }

        let notice = plan(&state("0.43.0", now), "0.42.0", now, true)
            .notice
            .unwrap();

        assert_eq!(
            notice.text,
            "jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`"
        );
    }

    #[test]
    fn a_notice_is_shown_once_a_day_per_version() {
        let mut s = state("0.43.0", 5_000_000);

        s.record_shown("0.43.0", 5_000_000);
        assert_eq!(plan(&s, "0.42.0", 5_000_000 + 23 * HOUR, true).notice, None);
        assert!(
            plan(&s, "0.42.0", 5_000_000 + 24 * HOUR, true)
                .notice
                .is_some()
        );
        // An unthrottled caller always gets it, and a newer release is news again.
        assert!(plan(&s, "0.42.0", 5_000_000 + HOUR, false).notice.is_some());
        s.latest = Some("0.44.0".into());
        assert!(plan(&s, "0.42.0", 5_000_000 + HOUR, true).notice.is_some());
    }

    #[test]
    fn a_failed_lookup_keeps_the_known_release_and_waits_out_the_interval() {
        let mut s = state("0.43.0", 100);

        s.record_check(None, 500);
        assert_eq!(s.latest.as_deref(), Some("0.43.0"));
        assert_eq!(s.checked, 500);
        s.record_check(Some("not a version"), 600);
        assert_eq!(s.latest.as_deref(), Some("0.43.0"));
        s.record_check(Some("0.44.0"), 700);
        assert_eq!(s.latest.as_deref(), Some("0.44.0"));
    }

    #[test]
    fn ci_and_the_opt_out_turn_it_off() {
        let with = |name: &'static str, value: &'static str| {
            move |key: &str| (key == name).then(|| value.to_owned())
        };

        assert!(!disabled(|_| None));
        assert!(disabled(with("CI", "true")));
        assert!(disabled(with("JACKET_NO_UPDATE_CHECK", "1")));
        assert!(!disabled(with("JACKET_NO_UPDATE_CHECK", "")));
    }

    #[test]
    fn the_file_is_written_whole_and_read_back() {
        let dir = std::env::temp_dir().join(format!("jacket-update-{}", std::process::id()));
        let path = dir.join("nested").join("update-check");
        let s = state("0.43.0", 42);

        assert_eq!(State::read(&path), State::default());
        s.write(&path).unwrap();
        assert_eq!(State::read(&path), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
