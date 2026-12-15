//! How long the editor loop lets input stay quiet before it starts a step an edit left to do.
use std::time::Duration;

/// The shortest and the longest quiet interval.
const QUIET: std::ops::RangeInclusive<Duration> =
    Duration::from_millis(15)..=Duration::from_millis(200);

/// How long input must stay quiet before a step is started again, given what the step took
/// last time: a quarter of that, within [`QUIET`]. A step that is cheap follows an edit
/// closely; one that takes long, and is stopped by every keystroke that arrives meanwhile,
/// waits for typing to pause.
pub fn quiet_before(last: Duration) -> Duration {
    (last / 4).clamp(*QUIET.start(), *QUIET.end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cheap_step_does_not_wait_the_longest_interval() {
        assert_eq!(
            quiet_before(Duration::from_millis(8)),
            Duration::from_millis(15)
        );
        assert!(quiet_before(Duration::from_millis(40)) < Duration::from_millis(200));
    }

    #[test]
    fn a_costly_step_waits_for_typing_to_pause() {
        assert_eq!(
            quiet_before(Duration::from_secs(3)),
            Duration::from_millis(200)
        );
        assert!(
            quiet_before(Duration::from_millis(400)) > quiet_before(Duration::from_millis(100))
        );
    }
}
