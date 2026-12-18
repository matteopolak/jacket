//! The `--target NAME` words of a command line for the targets jacket builds itself (`android`,
//! `web`), which a plain `jaic` run does not know.
use std::ffi::OsString;

/// The index where the program's own words begin (`-` or `--`), or the end.
fn program_start(args: &[OsString]) -> usize {
    args.iter()
        .position(|a| a == "-" || a == "--")
        .unwrap_or(args.len())
}

/// Whether `args` ask for target `name` (`--target name`, `-target name`, `--target=name`).
pub(crate) fn selected(args: &[OsString], name: &str) -> bool {
    let words = &args[..program_start(args)];

    words.iter().enumerate().any(|(at, word)| {
        let word = word.to_string_lossy();

        word.strip_prefix("--target=")
            .or_else(|| word.strip_prefix("-target="))
            .is_some_and(|value| value == name)
            || (matches!(word.as_ref(), "--target" | "-target")
                && words.get(at + 1).is_some_and(|next| next == name))
    })
}

/// `args` with the words that select target `name` replaced by `with`.
pub(crate) fn replace(args: &[OsString], name: &str, with: &[&str]) -> Vec<OsString> {
    let region = program_start(args);
    let mut kept = Vec::new();
    let mut words = args.iter().enumerate();

    while let Some((at, word)) = words.next() {
        let target = at < region
            && match word.to_string_lossy().as_ref() {
                spelled
                    if spelled
                        .strip_prefix("--target=")
                        .or_else(|| spelled.strip_prefix("-target="))
                        .is_some_and(|value| value == name) =>
                {
                    true
                }
                "--target" | "-target" => {
                    let next = args.get(at + 1).is_some_and(|n| n == name) && at + 1 < region;

                    if next {
                        words.next();
                    }

                    next
                }
                _ => false,
            };

        if target {
            kept.extend(with.iter().map(OsString::from));
        } else {
            kept.push(word.clone());
        }
    }

    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_target_is_found_in_every_spelling_and_not_after_the_programs_words() {
        assert!(selected(&args(&["--target", "web"]), "web"));
        assert!(selected(&args(&["-o", "-target=web"]), "web"));
        assert!(selected(&args(&["--target=web"]), "web"));
        assert!(!selected(&args(&["--target", "web"]), "android"));
        assert!(!selected(&args(&["--target", "webby"]), "web"));
        assert!(!selected(&args(&["--", "--target", "web"]), "web"));
    }

    #[test]
    fn the_words_of_a_target_are_replaced_and_the_rest_kept() {
        assert_eq!(
            replace(&args(&["a.jai", "--target", "web", "-o"]), "web", &[]),
            args(&["a.jai", "-o"])
        );
        assert_eq!(
            replace(&args(&["-target=web", "-quiet"]), "web", &["-os", "wasm"]),
            args(&["-os", "wasm", "-quiet"])
        );
        assert_eq!(
            replace(&args(&["--", "--target", "web"]), "web", &[]),
            args(&["--", "--target", "web"])
        );
    }
}
