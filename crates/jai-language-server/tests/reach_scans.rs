//! Telling whether a project file is reached by any entry's program walks every entry's loads
//! and imports. It is done once per change of what it reads, not once per file whose
//! diagnostics are asked for. These are call counts, not timings.
use jai_language_server::{DiagnosticCode, Session};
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
    let (s, dir, _) = opened();
    let stray = s
        .diagnostics(&test_support::lsp::uri_of(&dir.join("stray.jai")))
        .unwrap();

    assert!(
        stray.iter().any(|d| d.code == DiagnosticCode::NotInProgram),
        "{stray:?}"
    );
}
