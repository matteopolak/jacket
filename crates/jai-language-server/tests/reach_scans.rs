//! A project file that no entry's program reaches is told so. How often the entries are walked
//! to find that out is in `internals/reach_scans.rs`.
use test_support::lsp::server::Setup;

const FILES: usize = 12;

pub(crate) fn files() -> Vec<(String, String)> {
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
