//! jaifmt reads procedure headers from tokens (`stdlib/Extensions/Jai_Format/headers.jai`) to
//! know which commas of a list belong to a return list. Its rule must be the compiler's: both
//! read every Jai file of the repository, and each return list must end at the same byte.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::ast::relocate::for_each_header;
use jaic::lexer::{Lexed, P, Tok};
use jaic::source::FileId;

use super::{TempDir, exe_path, jaic, repo_root};

/// For each `->` with return values, its byte offset and the end of the last one, as jaic's
/// parser reads `text`. `None` when the file does not parse.
fn compiler_ends(text: &str) -> Option<BTreeMap<i64, i64>> {
    let mut file = jaic::parser::parse_file(FileId(0), text).ok()?;
    let mut values = Vec::new();

    for_each_header(&mut file, |header| {
        if let (Some(first), Some(last)) = (header.returns.first(), header.returns.last()) {
            values.push((first.span.start, last.span.end));
        }
    });

    let lexed = Lexed::new(FileId(0), text);
    let mut ends = BTreeMap::new();

    for (first, end) in values {
        let mut at = lexed
            .tokens
            .partition_point(|token| token.span.start < first);

        // Back from the first value to the `->`, over the `(` of a list in parentheses.
        while at > 0 {
            at -= 1;

            if matches!(lexed.tokens[at].tok, Tok::Punct(P::Arrow)) {
                break;
            }
        }

        ends.insert(i64::from(lexed.tokens[at].span.start), i64::from(end));
    }

    Some(ends)
}

/// The Jai files under `dir`, leaving out the untrusted corpus and build output.
fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if entry.file_type().unwrap().is_dir() {
            if !(name.starts_with('.') || name == "target" || name == "corpus") {
                jai_files(&path, out);
            }
        } else if name.ends_with(".jai") {
            out.push(path);
        }
    }
}

#[test]
fn return_lists_end_where_the_compiler_ends_them() {
    let dir = TempDir::new("native-formatter-headers");
    let exe = exe_path(&dir, "return_lists");
    let build = jaic!()
        .arg(repo_root().join("crates/jaic-cli/tests/formatter_headers/driver.jai"))
        .arg("-exe")
        .arg(&exe)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut files = Vec::new();

    jai_files(&repo_root(), &mut files);
    files.sort();

    let mut expected = BTreeMap::new();

    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };

        if let Some(ends) = compiler_ends(&text) {
            expected.insert(path.to_string_lossy().into_owned(), ends);
        }
    }

    let list = dir.join("files.txt");
    let names: Vec<&str> = expected.keys().map(String::as_str).collect();

    std::fs::write(&list, names.join("\n")).unwrap();

    let output = Command::new(&exe).arg(&list).output().unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut found: BTreeMap<String, BTreeMap<i64, i64>> = BTreeMap::new();
    let mut current = String::new();

    for line in String::from_utf8(output.stdout).unwrap().lines() {
        if let Some(path) = line.strip_prefix("file ") {
            current = path.to_owned();
            found.entry(current.clone()).or_default();
        } else {
            let (arrow, end) = line.split_once(' ').unwrap();

            found
                .get_mut(&current)
                .unwrap()
                .insert(arrow.parse().unwrap(), end.parse().unwrap());
        }
    }

    let mut differences = Vec::new();

    for (path, ends) in &expected {
        let ours = &found[path];

        for arrow in ends.keys().chain(ours.keys()) {
            if ends.get(arrow) != ours.get(arrow) {
                differences.push(format!(
                    "{path}: `->` at byte {arrow}: jaic ends at {:?}, jaifmt at {:?}",
                    ends.get(arrow),
                    ours.get(arrow)
                ));
            }
        }
    }

    differences.sort();
    differences.dedup();

    assert!(
        differences.is_empty(),
        "{} differences:\n{}",
        differences.len(),
        differences[..differences.len().min(40)].join("\n")
    );

    let cases = repo_root().join("crates/jaic-cli/tests/formatter_headers/cases.jai");
    // Compared as paths: Windows walks the tree with `\` where the name above has `/`.
    let (_, cases) = expected
        .iter()
        .find(|(path, _)| Path::new(path) == cases)
        .expect("cases.jai parses");

    assert!(
        cases.len() > 50,
        "{} return lists in cases.jai",
        cases.len()
    );
}
