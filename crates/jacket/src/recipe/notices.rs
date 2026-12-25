//! The licence notices a source keeps in comments rather than in a licence file, gathered into
//! one file beside the built library.
use std::path::Path;

/// The file the notices are written to.
pub(super) const FILE: &str = "THIRD-PARTY-NOTICES.txt";

/// The notices of the files `entries` name in `tree`, each once, under the files that hold it.
/// An entry is a file, or `folder/*.ext` for every file of a folder with that ending. One listed file
/// may hold none (it is in the public domain), but finding no notice in any of them is an error.
///
/// ```ignore
/// let text = gather(tree, &["src/libm/*.c".into()])?;
/// ```
pub(super) fn gather(tree: &Path, entries: &[String]) -> Result<String, String> {
    let mut notices: Vec<(String, Vec<String>)> = Vec::new();

    for name in files(tree, entries)? {
        let path = tree.join(&name);
        let text = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;

        for notice in in_text(&String::from_utf8_lossy(&text), name.ends_with(".xml")) {
            match notices.iter_mut().find(|(n, _)| *n == notice) {
                Some((_, held)) => held.push(name.clone()),
                None => notices.push((notice, vec![name.clone()])),
            }
        }
    }

    if notices.is_empty() {
        return Err(format!(
            "{}: no licence notice in {}",
            tree.display(),
            entries.join(", ")
        ));
    }

    let blocks: Vec<String> = notices
        .iter()
        .map(|(notice, held)| format!("{}\n\n{notice}\n", held.join(", ")))
        .collect();

    Ok(blocks.join("\n"))
}

/// The files the entries name, a folder's in name order.
fn files(tree: &Path, entries: &[String]) -> Result<Vec<String>, String> {
    let mut names = Vec::new();

    for entry in entries {
        let Some((folder, ending)) = entry.split_once("/*") else {
            names.push(entry.clone());
            continue;
        };
        let path = tree.join(folder);
        let listed = std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut found: Vec<String> = listed
            .flatten()
            .filter_map(|file| file.file_name().into_string().ok())
            .filter(|file| file.ends_with(ending))
            .map(|file| format!("{folder}/{file}"))
            .collect();

        if found.is_empty() {
            return Err(format!("{}: no file ends in {ending}", path.display()));
        }

        found.sort();
        names.append(&mut found);
    }

    Ok(names)
}

/// The notices of one file: its comments that state a copyright, or else those that name a licence
/// by its SPDX identifier, or an XML file's `<copyright>` elements.
fn in_text(text: &str, xml: bool) -> Vec<String> {
    if !xml {
        let all = comments(text);
        let mut found: Vec<&str> = all
            .iter()
            .filter(|comment| comment.lines().any(states_copyright))
            .copied()
            .collect();

        if found.is_empty() {
            found = all
                .into_iter()
                .filter(|comment| comment.contains("SPDX-License-Identifier:"))
                .collect();
        }

        return found.into_iter().map(str::to_string).collect();
    }

    text.split("<copyright>")
        .skip(1)
        .filter_map(|after| after.split_once("</copyright>"))
        .map(|(body, _)| body.trim().to_string())
        .collect()
}

/// Whether a line names the holder of a copyright, rather than only using the word.
fn states_copyright(line: &str) -> bool {
    let line = line.to_ascii_lowercase();

    line.contains("copyright")
        && (line.contains("(c)")
            || line.contains('©')
            || line
                .split(|c: char| !c.is_ascii_digit())
                .any(|n| n.len() == 4 && (n.starts_with("19") || n.starts_with("20"))))
}

/// The comments of C source: each block comment, and each run of lines that hold nothing but a
/// `//` comment as one.
fn comments(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let line_end = |from: usize| text[from..].find('\n').map_or(text.len(), |n| from + n);
    let mut found = Vec::new();
    let mut at = 0;

    while at < bytes.len() {
        match (bytes[at], bytes.get(at + 1)) {
            (b'/', Some(b'*')) => {
                let Some(length) = text[at + 2..].find("*/") else {
                    break;
                };
                let end = at + 2 + length + 2;

                found.push(&text[at..end]);
                at = end;
            }
            (b'/', Some(b'/')) => {
                let mut end = line_end(at);

                // The following lines join the run while each starts its own `//` comment.
                while end < text.len() {
                    let next = line_end(end + 1);

                    if !text[end + 1..next].trim_start().starts_with("//") {
                        break;
                    }

                    end = next;
                }

                found.push(text[at..end].trim_end());
                at = end;
            }
            (quote @ (b'"' | b'\''), _) => {
                at += 1;

                // A literal ends at its quote; an apostrophe in `#error` text ends at the line.
                while at < bytes.len() && bytes[at] != quote && bytes[at] != b'\n' {
                    at += if bytes[at] == b'\\' {
                        2
                    } else {
                        1
                    };
                }

                at += 1;
            }
            _ => at += 1,
        }
    }

    found
}
