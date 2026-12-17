# Changing Update notice

Notes for changing the code behind [Update notice](../../../tools/update-notice.md).

- Intervals, the file format and the rule for when to look or speak are in `crates/jacket-config/src/update.rs` (`CHECK_INTERVAL`, `NOTICE_INTERVAL`, `plan`). Both tools use `plan`, so they cannot disagree.
- `jacket`: `crates/jacket/src/update.rs` runs the check before and after a command, and holds the hidden `internal-update-check`. The lookup is `upgrade::latest_version`. It takes the same `Source` trait that `jacket upgrade`'s tests fake, so no test reaches the network.
- `jailsp`: `JsonSession::set_update_check` takes the check as a closure; `main.rs` supplies the real one and tests supply a fake.
- A second writer is not locked. The lookup re-reads the file before writing, so the worst a race does is repeat a note.
- The lookup needs `curl` and GitHub's releases API. A missing `curl` is a failed lookup. `jacket_config::update` is shared by `jacket` and `jailsp`.
