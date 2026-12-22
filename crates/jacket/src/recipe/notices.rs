//! The licence notices a source keeps in comments rather than in a licence file, gathered into
//! one file beside the built library.
use std::path::Path;

/// The file the notices are written to.
pub(super) const FILE: &str = "THIRD-PARTY-NOTICES.txt";

/// The notices of the files `entries` name in `tree`, each once, under the files that hold it.
/// An entry is a file, or `folder/*.ext` for every file of a folder with that ending.
///
/// ```ignore
/// let text = gather(tree, &["src/libm/*.c".into()])?;
/// ```
pub(super) fn gather(tree: &Path, entries: &[String]) -> Result<String, String> {
    let mut notices: Vec<(String, Vec<String>)> = Vec::new();

    for name in files(tree, entries)? {
        let path = tree.join(&name);
        let text = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let found = in_text(&String::from_utf8_lossy(&text), name.ends_with(".xml"));

        if found.is_empty() {
            continue;
        }

        for notice in found {
            match notices.iter_mut().find(|(n, _)| *n == notice) {
                Some((_, held)) => held.push(name.clone()),
                None => notices.push((notice, vec![name.clone()])),
            }
        }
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

/// The notices of one file: its C comments that name a copyright, or an XML file's
/// `<copyright>` elements.
fn in_text(text: &str, xml: bool) -> Vec<String> {
    let (open, close) = if xml {
        ("<copyright>", "</copyright>")
    } else {
        ("/*", "*/")
    };
    let mut rest = text;
    let mut found = Vec::new();

    while let Some((_, after)) = rest.split_once(open) {
        let Some((body, next)) = after.split_once(close) else {
            break;
        };

        if xml {
            found.push(body.trim().to_string());
        } else if body.to_ascii_lowercase().contains("copyright") {
            found.push(format!("{open}{body}{close}"));
        }

        rest = next;
    }

    found
}
