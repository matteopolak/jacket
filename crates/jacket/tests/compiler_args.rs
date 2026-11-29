//! The arguments a recording stand-in compiler saw, for tests of what jacket passes to jaic.

/// `lines` without the `-output_path` and `-intermediate_path` jacket adds for the project's
/// output folder (`docs/tools/output-folder.md`), which `output_folder.rs` tests.
pub(crate) fn without_output_folder(lines: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = Vec::new();
    let mut lines = lines.peekable();

    while let Some(line) = lines.next() {
        let placed = lines.peek().is_some_and(|v| v.contains("/target/"));

        if (line == "-output_path" || line == "-intermediate_path") && placed {
            lines.next();
        } else {
            seen.push(line);
        }
    }

    seen
}
