//! Locations in library sources are written without line and column in expected output.

/// `line` with `:line` or `:line:column` removed after each `.jai` path under `$STDLIB` or `$IMPORTn`.
pub(super) fn without_lines(mut line: String) -> String {
    let mut from = 0;

    while let Some(found) = ["$STDLIB/", "$IMPORT"]
        .iter()
        .filter_map(|name| line[from..].find(name))
        .min()
    {
        from += found + 1;
        let Some(start) = line[from..]
            .match_indices(':')
            .map(|(at, _)| from + at)
            .find(|&at| number_end(&line, at) > at)
        else {
            break;
        };

        // Other files are inputs, such as a test's fixtures: their lines are what a test checks.
        if !line[..start].ends_with(".jai") {
            continue;
        }

        let end = number_end(&line, number_end(&line, start));

        line.replace_range(start..end, "");
    }

    line
}

/// Where the `:digits` at `at` ends; `at` itself when there is none.
fn number_end(line: &str, at: usize) -> usize {
    let digits = line[at..].strip_prefix(':').map_or(0, |rest| {
        rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len()
    });

    if digits == 0 {
        at
    } else {
        at + 1 + digits
    }
}
