//! Telling whether a project file is reached by any entry's program walks every entry's loads
//! and imports. It is done once per change of what it reads, not once per file whose
//! diagnostics are asked for. These are call counts, not timings.
use jai_language_server::Session;
use test_support::lsp::server::Setup;
use test_support::lsp::{open_from_disk, project, workspace_session};

const FILES: usize = 12;

fn files() -> Vec<(String, String)> {
    let mut files = vec![(
        "jacket.toml".to_string(),
        "[project]\nentry = [\"main.jai\"]\n".to_string(),
    )];
    let loads: String = (0..FILES)
        .map(|n| format!("#load \"part{n}.jai\";\n"))
        .collect();

    files.push((
        "main.jai".into(),
        format!("#import \"Basic\";\n{loads}main :: () {{ print(\"%\\n\", part0()); }}\n"),
    ));

    for n in 0..FILES {
        files.push((
            format!("part{n}.jai"),
            format!("part{n} :: () -> int {{ return {n}; }}\n"),
        ));
    }

    files.push(("stray.jai".into(), "stray :: () {}\n".into()));
    files
}

fn opened() -> (Session, test_support::TempDir, Vec<String>) {
    let files = files();
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    let dir = project("reach-scans", &borrowed);
    let mut s = workspace_session(dir.path());
    let names: Vec<String> = files
        .iter()
        .map(|(n, _)| n.clone())
        .filter(|n| n.ends_with(".jai"))
        .collect();

    for name in &names {
        open_from_disk(&mut s, dir.path(), name);
    }

    (s, dir, names)
}

#[test]
fn each_file_does_not_walk_the_entries_again() {
    let (s, dir, names) = opened();
    let before = s.reach_scans();

    for name in &names {
        let uri = test_support::lsp::uri_of(&dir.join(name));

        s.diagnostics(&uri).unwrap();
    }

    let walks = s.reach_scans() - before;

    assert!(
        walks <= 2,
        "{walks} walks of the entries' programs for {} files",
        names.len()
    );
}

#[test]
fn a_file_no_entry_reaches_is_still_told() {
    let files = files();
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    let mut server = Setup::stdlib().project(&borrowed).start();
    let opened: Vec<_> = borrowed
        .iter()
        .filter(|(name, _)| name.ends_with(".jai"))
        .map(|(name, _)| server.open_disk(name))
        .collect();
    // `stray.jai` is the last file.
    let stray = server.diagnostics(opened.last().unwrap());

    assert!(
        stray.iter().any(|d| d.code == "not-in-program"),
        "{stray:?}"
    );
}

fn replace(s: &mut Session, uri: &jai_language_server::DocumentUri, version: i32, text: &str) {
    s.change(
        uri,
        version,
        &[jai_language_server::TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

/// The entries of the workspace and what they reach are worked out again for an edit that can
/// change them (a `#load`), not for one that cannot (a procedure pasted).
#[test]
fn an_edit_that_leaves_the_loads_alone_does_not_find_the_programs_again() {
    let (mut s, dir, _) = opened();
    let uri = test_support::lsp::uri_of(&dir.join("part1.jai"));
    let text = std::fs::read_to_string(dir.join("part1.jai")).unwrap();

    s.diagnostics(&uri).unwrap();
    let (entries, walks) = (s.entry_scans(), s.reach_scans());

    // The first edit may compile the program the file belongs to.
    replace(
        &mut s,
        &uri,
        2,
        &format!("{text}extra :: () -> int {{ return 1; }}\n"),
    );
    s.diagnostics(&uri).unwrap();
    let (entries, walks) = (s.entry_scans().max(entries), s.reach_scans().max(walks));

    replace(
        &mut s,
        &uri,
        3,
        &format!("{text}extra :: () -> int {{ return 2; }}\nmore :: () -> int {{ return 3; }}\n"),
    );
    s.diagnostics(&uri).unwrap();
    assert_eq!(s.entry_scans(), entries, "the programs were found again");
    assert_eq!(s.reach_scans(), walks, "the programs were walked again");

    // A `#load` is what the programs are made of.
    replace(&mut s, &uri, 4, &format!("#load \"part2.jai\";\n{text}"));
    s.diagnostics(&uri).unwrap();
    assert!(
        s.entry_scans() > entries || s.reach_scans() > walks,
        "the programs were not looked at again"
    );
}
