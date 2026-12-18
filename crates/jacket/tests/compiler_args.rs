//! The arguments a recording stand-in compiler saw, for tests of what jacket passes to jaic.
use jacket_config::profile::Data;

/// `lines` without what jacket adds to every project build: the `-output_path`,
/// `-intermediate_path` and `-cache` of the project's output folder (`docs/tools/output-folder.md`, which
/// `output_folder.rs` tests), those folders in the `-build_settings` data, and the data of the
/// built-in `debug` profile (`build_profiles.rs` tests the rest).
pub(crate) fn without_build_defaults(lines: impl Iterator<Item = String>) -> Vec<String> {
    let debug = Data::parse(r#"{ profile = "debug" }"#).unwrap();
    let mut seen = Vec::new();
    let mut lines = lines.peekable();

    while let Some(line) = lines.next() {
        let placed = lines.peek().is_some_and(|v| v.contains("/target/"));

        if (line == "-output_path" || line == "-intermediate_path" || line == "-cache") && placed {
            lines.next();
        } else if line == "-build_settings"
            && let Some(Ok(mut data)) = lines.peek().map(|value| Data::parse(value))
        {
            lines.next();

            for path in [&mut data.output_path, &mut data.intermediate_path] {
                if path.as_ref().is_some_and(|p| p.contains("/target/")) {
                    *path = None;
                }
            }

            if data != debug {
                seen.push(line);
                seen.push(data.to_flag());
            }
        } else {
            seen.push(line);
        }
    }

    seen
}
