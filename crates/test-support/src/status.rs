//! Reading the status `jaic` prints on standard error (`JAIC_PROGRESS=plain`).

/// The code generator a build's status names: the note on the `codegen` row, such as
/// `cranelift 0.134.4`, without the thread count after it. `None` when the build printed no
/// `codegen` row or the row names no backend.
///
/// ```
/// let stderr = "> hello\n  codegen   35 ms   2%  cranelift 0.134.4 . 10 threads\n";
/// assert_eq!(
///     test_support::status::backend(stderr).as_deref(),
///     Some("cranelift 0.134.4")
/// );
/// assert_eq!(test_support::status::backend("> hello\n"), None);
/// ```
pub fn backend(stderr: &str) -> Option<String> {
    let row = stderr
        .lines()
        .map(str::trim_start)
        .find(|line| line.starts_with("codegen "))?;
    let note = row[row.find('%')? + 1..].trim().replace(" \u{b7} ", " . ");
    let note = note.split(" . ").next()?.trim();

    (!note.is_empty() && !note.ends_with("threads")).then(|| note.to_string())
}
