//! Which units of the standard library cannot be stored, and why.
//! Ours: a unit that stops being storable, or becomes storable, changes the list for its host (`unit_gaps.<os>.txt`: the platform modules differ, so each host has its own).
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// The units that `name`, imported alone, loads and cannot store, with why, as `(unit, why)`.
///
/// Each module has a compile and a unit cache of its own: a unit already stored by an earlier module would not be
/// checked again and so would not report its gap.
fn gaps_of(stdlib: &Path, name: &str) -> Vec<(String, String)> {
    let mut options = Options::host();

    options.import_paths = vec![stdlib.to_path_buf()];
    options.set_stdlib(&NativeFs, stdlib);
    options.unit_cache = Some(Arc::new(UnitCache::default()));

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    let source = format!("#import \"{name}\";\nmain :: () {{}}\n");

    if let Err(d) = compiler
        .begin_sources(&[ProgramSource::String(source)])
        .and_then(|()| compiler.finish_program())
    {
        return vec![(
            format!("{name} (importing it)"),
            format!("does not compile alone: {}", d.message),
        )];
    }

    compiler.fill_unit_cache(&[]);

    compiler
        .unit_gaps
        .iter()
        .map(|(entry, why)| {
            let rel = slashed(entry.strip_prefix(stdlib).unwrap_or(entry));

            (rel, slashed_text(&without_lines(why), stdlib))
        })
        .collect()
}

/// The units each of the library's modules loads that cannot be stored, with why. The modules are independent
/// compiles, so they are shared out over the machine's threads.
fn gaps() -> BTreeMap<String, String> {
    let stdlib = test_support::repo::root().join("stdlib");
    let mut names = modules(&stdlib, "");

    names.extend(modules(&stdlib, "Extensions"));

    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut found: Vec<(usize, Vec<(String, String)>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();

                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);

                        let Some(name) = names.get(at) else {
                            return mine;
                        };

                        mine.push((at, gaps_of(&stdlib, name)));
                    }
                })
            })
            .collect();

        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });

    // In module order, so that the first module to load a unit is the one whose reason is kept.
    found.sort_by_key(|(at, _)| *at);

    let mut all = BTreeMap::new();

    for (_, gaps) in found {
        for (unit, why) in gaps {
            all.entry(unit).or_insert(why);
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
