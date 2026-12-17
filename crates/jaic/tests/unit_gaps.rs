//! Which units of the standard library cannot be stored, and why.
//! Ours: a unit that stops being storable, or becomes storable, changes the list for its host (`unit_gaps.<os>.txt`: the platform modules differ, so each host has its own).
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use jaic::sema::unit_cache::UnitCache;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// The directories of `dir` that hold a `module.jai`, as names to import.
fn modules(root: &Path, dir: &str) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(root.join(dir))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().join("module.jai").is_file())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();

            if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            }
        })
        .collect();

    found.sort();
    found
}

/// What stops the unit at `entry` being stored, with the line numbers left out.
fn without_lines(reason: &str) -> String {
    match reason.rsplit_once(" at ") {
        Some((head, at)) => match at.rsplit_once(':') {
            Some((file, _)) => format!("{head} in {file}"),
            None => reason.to_string(),
        },
        None => reason.to_string(),
    }
}

/// `path` with `/` between its parts on every host.
fn slashed(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// `text` with the library's folder taken out of the paths in it and `/` between their parts.
fn slashed_text(text: &str, stdlib: &Path) -> String {
    let root = format!("{}{}", stdlib.display(), std::path::MAIN_SEPARATOR);

    let text = text.replace(&root, "");

    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// The units each of the library's modules loads that cannot be stored, with why.
fn gaps() -> BTreeMap<String, String> {
    let stdlib = test_support::repo::root().join("stdlib");
    let mut all = BTreeMap::new();
    let mut names = modules(&stdlib, "");

    names.extend(modules(&stdlib, "Extensions"));

    for name in names {
        let mut options = Options::host();

        options.import_paths = vec![stdlib.clone()];
        options.set_stdlib(&NativeFs, &stdlib);
        options.unit_cache = Some(Arc::new(UnitCache::default()));

        let mut compiler = Compiler::new(options, Arc::new(NativeFs));
        let source = format!("#import \"{name}\";\nmain :: () {{}}\n");

        if let Err(d) = compiler
            .begin_sources(&[ProgramSource::String(source)])
            .and_then(|()| compiler.finish_program())
        {
            all.entry(format!("{name} (importing it)"))
                .or_insert(format!("does not compile alone: {}", d.message));
            continue;
        }

        compiler.fill_unit_cache();

        for (entry, why) in &compiler.unit_gaps {
            let rel = slashed(entry.strip_prefix(&stdlib).unwrap_or(entry));
            let why = slashed_text(&without_lines(why), &stdlib);

            all.entry(rel).or_insert(why);
        }
    }

    all
}

#[test]
fn the_units_of_the_library_that_cannot_be_stored_are_the_ones_listed() {
    let found: String = gaps()
        .iter()
        .map(|(unit, why)| format!("{unit}: {why}\n"))
        .collect();
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/unit_gaps.{}.txt", std::env::consts::OS));

    let listed = std::fs::read_to_string(&file).unwrap_or_default();

    assert_eq!(
        found, listed,
        "the units that cannot be stored changed: a unit that became storable leaves tests/unit_gaps.<os>.txt, and a new gap is added to it with its reason. Now:\n{found}"
    );
}
