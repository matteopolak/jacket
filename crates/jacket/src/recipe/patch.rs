//! Patches beside a recipe, applied to a copy of the fetched source before it is read or built.

use std::path::{Component, Path};

/// Applies the unified diff `text` to the source in `tree`. Every line it keeps or removes must be
/// in the file at the line it says: a patch for another version is an error, never a guess. The
/// text before the first file says why the patch is there, and must not be empty.
///
/// ```ignore
/// apply("Why.\n--- a/x.c\n+++ b/x.c\n@@ -1 +1 @@\n-int a;\n+int b;\n", tree)?;
/// ```
pub(super) fn apply(text: &str, tree: &Path) -> Result<(), String> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines
        .iter()
        .position(|line| line.starts_with("--- "))
        .ok_or("it changes no file")?;

    if lines[..first].iter().all(|line| line.trim().is_empty()) {
        return Err("it does not say, before its first file, what it is for".into());
    }

    let mut rest = &lines[first..];

    while !rest.is_empty() {
        rest = file(rest, tree)?;
    }

    Ok(())
}

/// Applies the changes of the first file of `lines`; returns the lines after them.
fn file<'a, 'b>(lines: &'b [&'a str], tree: &Path) -> Result<&'b [&'a str], String> {
    let name = |line: Option<&&'a str>, mark: &str, side: &str| {
        line.and_then(|line| line.strip_prefix(mark))
            .and_then(|path| path.split('\t').next())
            .and_then(|path| path.strip_prefix(side))
    };
    let path = name(lines.first(), "--- ", "a/")
        .filter(|path| name(lines.get(1), "+++ ", "b/") == Some(*path))
        .ok_or_else(|| {
            format!(
                "`{}` does not start the changes of a file: `--- a/<file>`, then `+++ b/<file>`",
                lines[0]
            )
        })?;

    if !Path::new(path)
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(format!("`{path}` is not a path inside the source"));
    }

    let place = tree.join(path);
    let old = std::fs::read_to_string(&place).map_err(|e| format!("{path}: {e}"))?;
    let old: Vec<&str> = old.split('\n').collect();
    let mut new = Vec::new();
    // How much of `old` is in `new`.
    let mut taken = 0;
    let mut rest = &lines[2..];

    while let Some(header) = rest.first().filter(|line| line.starts_with("@@ ")) {
        let (start, mut before, mut after) =
            range(header).ok_or_else(|| format!("{path}: `{header}` is not a hunk"))?;

        if start < taken || start > old.len() {
            return Err(format!(
                "{path}: `{header}` is not after the hunk before it"
            ));
        }

        new.extend_from_slice(&old[taken..start]);
        taken = start;
        rest = &rest[1..];

        while before > 0 || after > 0 {
            let line = *rest
                .first()
                .ok_or_else(|| format!("{path}: `{header}` ends early"))?;
            // Editors drop the space of an empty kept line.
            let (mark, text) = line.split_at_checked(1).unwrap_or((" ", ""));
            let (kept, removed) = (mark == " ", mark == "-");

            if !(kept || removed || mark == "+")
                || (mark != "+" && before == 0)
                || (!removed && after == 0)
            {
                return Err(format!("{path}: `{line}` does not belong in `{header}`"));
            }

            if mark != "+" {
                if old.get(taken) != Some(&text) {
                    return Err(format!(
                        "{path}: line {} is `{}`, not `{text}`",
                        taken + 1,
                        old.get(taken).unwrap_or(&"")
                    ));
                }

                taken += 1;
                before -= 1;
            }

            if !removed {
                new.push(text);
                after -= 1;
            }

            rest = &rest[1..];
        }
    }

    if taken == 0 && new.is_empty() {
        return Err(format!("{path}: it has no changes"));
    }

    if let Some(line) = rest.first().filter(|line| !line.starts_with("--- ")) {
        return Err(format!(
            "{path}: `{line}` is neither a hunk nor another file"
        ));
    }

    new.extend_from_slice(&old[taken..]);
    std::fs::write(&place, new.join("\n")).map_err(|e| format!("{path}: {e}"))?;

    Ok(rest)
}

/// `@@ -start,before +start,after @@`: how many lines come before the hunk, and its two lengths.
fn range(header: &str) -> Option<(usize, usize, usize)> {
    let mut words = header.strip_prefix("@@ -")?.split(' ');
    let pair = |text: &str| -> Option<(usize, usize)> {
        let (start, count) = text.split_once(',').unwrap_or((text, "1"));

        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let (start, before) = pair(words.next()?)?;
    let (_, after) = pair(words.next()?.strip_prefix('+')?)?;

    if words.next() != Some("@@") {
        return None;
    }

    // A hunk that only adds names the line it adds after.
    let start = if before == 0 {
        start
    } else {
        start.checked_sub(1)?
    };

    Some((start, before, after))
}

#[cfg(test)]
mod tests {
    use test_support::TempDir;

    use super::apply;

    const OLD: &str = "one\ntwo\n\nfour\nfive\n";
    const PATCH: &str = "Why.\n\n--- a/s/x.c\n+++ b/s/x.c\n@@ -1,3 +1,3 @@ int f()\n one\n-two\n+2\n\n@@ -5,0 +6 @@\n+six\n--- a/y.c\n+++ b/y.c\n@@ -1 +1 @@\n-y\n+z\n";

    fn patched(patch: &str) -> Result<(String, String), String> {
        let dir = TempDir::new("recipe-patch");

        dir.write("s/x.c", OLD);
        dir.write("y.c", "y\n");
        apply(patch, dir.path())?;
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();

        Ok((read("s/x.c"), read("y.c")))
    }

    #[test]
    fn a_patch_changes_the_lines_it_names() {
        assert_eq!(
            patched(PATCH).unwrap(),
            ("one\n2\n\nfour\nfive\nsix\n".into(), "z\n".into())
        );
    }

    #[test]
    fn a_patch_that_does_not_fit_exactly_is_an_error_saying_where() {
        for (from, to, said) in [
            ("Why.", "", "what it is for"),
            ("-two", "-too", "line 2 is `two`, not `too`"),
            (
                "@@ -1,3 +1,3 @@",
                "@@ -2,3 +2,3 @@",
                "line 2 is `two`, not `one`",
            ),
            (
                "@@ -5,0 +6 @@",
                "@@ -2,0 +6 @@",
                "is not after the hunk before it",
            ),
            (
                "@@ -5,0 +6 @@",
                "@@ -50,0 +6 @@",
                "is not after the hunk before it",
            ),
            ("@@ -1,3 +1,3 @@", "@@ first @@", "is not a hunk"),
            ("@@ -1 +1 @@\n-y", "@@ -1,2 +1,2 @@\n-y", "ends early"),
            (
                "+z\n",
                "+z\n\\ No newline at end of file\n",
                "neither a hunk",
            ),
            ("@@ -1 +1 @@\n-y\n+z\n", "", "no changes"),
            ("b/y.c", "b/w.c", "does not start the changes of a file"),
            (
                "a/y.c\n+++ b/y.c",
                "a/../y.c\n+++ b/../y.c",
                "inside the source",
            ),
            ("a/y.c\n+++ b/y.c", "a/w.c\n+++ b/w.c", "w.c: "),
        ] {
            let error = patched(&PATCH.replace(from, to)).unwrap_err();

            assert!(error.contains(said), "{said}\n{error}");
        }
    }
}
