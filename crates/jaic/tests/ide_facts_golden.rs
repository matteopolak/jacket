//! The editor facts a few programs record, compared with saved dumps. Every fact list is
//! sorted, so only what is recorded counts, not the order it was recorded in. Ids are written
//! as what they name (`E(name@file:offset)`), never as numbers: those depend on what the
//! host's library declared first.
//!
//! Library locations are written as the file alone (a procedure also gets `#n` among its
//! same-named siblings in that file), so editing the library never rewrites a dump. Facts
//! located in the library are left out: which library files a compile reads depends on the
//! host (each system has its own default allocator), so they would differ between machines.
//!
//! The dumps are `insta` snapshots in `tests/snapshots/`. After an intended change to what is
//! recorded, rewrite them with `INSTA_UPDATE=always cargo test -p jaic --test integration ide_facts_golden::`
//! (or `cargo insta review`) and read the diff.
//!
//! Ours: editor (IDE) facts and lookups of jaic
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::ide::verify::{self, Naming};
use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

fn repo() -> PathBuf {
    test_support::repo::root()
}

/// The facts recorded for `entry` and the files under `root`, as an editor analysis records
/// them: compile, check the rest, sketch the polymorphs nothing called.
fn facts(entry: &Path, root: &Path) -> String {
    let (compiler, errors) = compile(entry, root);

    dump(&compiler, errors)
}

/// The compile `facts` dumps, and the errors it found.
fn compile(entry: &Path, root: &Path) -> (Compiler, Vec<String>) {
    let stdlib = repo().join("stdlib");
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&jaic::sema::NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Arc::new(NativeFs));
    let mut ide = IdeFacts::new(vec![IdeRoot::under(root)]);

    ide.lint = true;
    compiler.ed.record(ide);
    let mut errors: Vec<String> = Vec::new();

    if let Err(e) = compiler
        .begin_sources(&[ProgramSource::File(entry.to_path_buf())])
        .and_then(|()| compiler.finish_program())
    {
        errors.push(e.message.clone());
    }

    errors.extend(compiler.ide_check_all().into_iter().map(|e| e.message));
    compiler.ide_sketch_polymorphs();
    (compiler, errors)
}

fn dump(c: &Compiler, errors: Vec<String>) -> String {
    let naming = Naming {
        root: repo(),
        library: Some(repo().join("stdlib")),
        placed: false,
    };

    let mut digest = verify::facts_digest(c, &naming, errors);

    for (_, lines) in &mut digest.sections {
        lines.retain(|line| !in_library(line));
    }

    let text = digest.render();

    // Snapshots spell paths with `/`.
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// Whether a digest line is about something in the library: its first word, the place or the
/// entity the fact is recorded for, names a library file.
fn in_library(line: &str) -> bool {
    let subject = line.split(' ').next().unwrap_or_default();

    subject.starts_with("stdlib/") || subject.contains("@stdlib/")
}

fn check(name: &str, entry: &str, root: &str) {
    // The snapshots name the Unix standard-library files (`Basic/filesystem.jai`).
    if cfg!(windows) {
        eprintln!("skipped {name}: the snapshot is recorded on a Unix host");

        return;
    }

    let repo = repo();
    let actual = facts(&repo.join(entry), &repo.join(root));

    test_support::assert_snapshot!(name, actual);
}

/// Runs `body` on a thread with room for deep checking.
fn big_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn library_facts_are_left_out_of_dumps() {
    assert!(in_library(
        "stdlib/Default_Allocator/default-c.jai Some(P(assert@stdlib/Basic/scalar.jai))"
    ));
    assert!(in_library(
        "E(heap@stdlib/Default_Allocator/default-heaps.jai) stdlib/Default_Allocator/default-heaps.jai"
    ));
    assert!(!in_library(
        "examples/type-variants/main.jai:105..110 Some(P(print@stdlib/Basic/print.jai))"
    ));
}

#[test]
fn type_variants() {
    big_stack(|| {
        check(
            "type-variants",
            "examples/type-variants/main.jai",
            "examples/type-variants/main.jai",
        );
    });
}

#[test]
fn polymorphs_and_static_branches() {
    big_stack(|| {
        for name in [
            "auto-bake-omitted-default",
            "baked-default-uses-poly",
            "dead-code-elimination",
            "macro-body-constants",
            "poly-infer-from-ifx",
            "backtick-defer-names",
        ] {
            let path = format!("tests/compiler/regressions/{name}.jai");

            check(name, &path, &path);
        }
    });
}

/// A digest with the hover and definition answers is the same for two compiles of one program
/// and says something about every name of the file.
#[test]
fn digests_of_one_program_agree_and_include_answers() {
    big_stack(|| {
        let repo = repo();
        let entry = repo.join("examples/type-variants/main.jai");
        let naming = Naming {
            root: repo.clone(),
            library: Some(repo.join("stdlib")),
            placed: false,
        };
        let digest = || {
            let (mut compiler, errors) = compile(&entry, &entry);
            let file = (0..compiler.src.sources.len() as u32)
                .map(jaic::source::FileId)
                .find(|&f| compiler.src.sources.get(f).path.as_file() == Some(entry.as_path()))
                .unwrap();

            verify::digest(&mut compiler, &naming, errors, &[file])
        };
        let (a, b) = (digest(), digest());

        assert_eq!(a, b, "{}", a.diff(&b));
        let lines = |name: &str| a.sections.iter().find(|(n, _)| n == name).unwrap().1.len();

        assert!(lines("hovers") > 20, "{}", lines("hovers"));
        assert!(lines("definitions") > 10, "{}", lines("definitions"));
    });
}

/// Each table the snapshots' programs leave empty is listed once a program fills it.
#[test]
fn a_digest_lists_the_rarely_filled_tables() {
    big_stack(|| {
        let dir = test_support::tmp::TempDir::new("ide-digest");
        let entry = dir.path().join("main.jai");

        std::fs::write(
            dir.path().join("backing.jai"),
            "pick :: (x: int) {}\npick :: (x: float) {}\n\
             V :: struct { x: int; }\n\
             operator + :: (a: V, b: V) -> V { return .{a.x + b.x}; }\n",
        )
        .unwrap();
        std::fs::write(
            &entry,
            "using,only(pick) #import,file \"backing.jai\";\n\
             #import \"Nowhere_To_Be_Found\";\n\
             Color :: enum { RED; }\n\
             B :: #import,file \"backing.jai\";\n\
             broken :: () { local: int = missing(); local += 1; }\n\
             main :: () { c: Color = .RED; v: B.V; v = v + v; pick(1); }\n",
        )
        .unwrap();
        let digest = verify::facts_digest(
            &compile(&entry, dir.path()).0,
            &Naming {
                root: dir.path().to_path_buf(),
                library: Some(repo().join("stdlib")),
                placed: false,
            },
            Vec::new(),
        );

        for name in [
            "operator_homes",
            "passed",
            "failed_locals",
            "inferred_expected",
            "enum_decls",
            "filter_targets",
            "missing_modules",
        ] {
            let lines = digest.sections.iter().find(|(n, _)| n == name);

            assert!(
                lines.is_some_and(|(_, lines)| !lines.is_empty()),
                "{name}: {}",
                digest.render()
            );
        }
    });
}

/// Writes the digest of every example and compiler regression program to `JAIC_DIGEST_DIR`, one
/// file each, so two builds of the compiler can be compared with `diff -r`: a change that only
/// reorganizes how facts are stored must leave every file as it was.
///
/// ```sh
/// JAIC_DIGEST_DIR=$PWD/target/digests-before cargo nextest run -p jaic --test integration --run-ignored only ide_facts_golden::sweep
/// ```
#[test]
#[ignore = "writes digests for comparing two builds; see the doc comment"]
fn sweep() {
    let Some(out) = jacket_config::env::DIGEST_DIR.os().map(PathBuf::from) else {
        panic!("set JAIC_DIGEST_DIR to the folder the digests go in");
    };
    let repo = repo();
    let mut programs: Vec<PathBuf> = Vec::new();

    for dir in std::fs::read_dir(repo.join("examples")).unwrap() {
        let main = dir.unwrap().path().join("main.jai");

        if main.is_file() {
            programs.push(main);
        }
    }

    for file in std::fs::read_dir(repo.join("tests/compiler/regressions")).unwrap() {
        let file = file.unwrap().path();

        if file.extension().is_some_and(|e| e == "jai") {
            programs.push(file);
        }
    }

    programs.sort();
    std::fs::create_dir_all(&out).unwrap();

    for program in programs {
        let name = program
            .strip_prefix(&repo)
            .unwrap()
            .to_string_lossy()
            .replace(['/', '\\'], "__");
        let naming = Naming {
            root: repo.clone(),
            library: Some(repo.join("stdlib")),
            placed: false,
        };
        let path = program.clone();
        let text = std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(move || {
                let (mut compiler, errors) = compile(&path, &path);
                let files: Vec<jaic::source::FileId> = (0..compiler.src.sources.len() as u32)
                    .map(jaic::source::FileId)
                    .filter(|&f| compiler.ide_records_source(f))
                    .collect();

                verify::digest(&mut compiler, &naming, errors, &files).render()
            })
            .unwrap()
            .join()
            .unwrap_or_else(|_| "panicked\n".to_string());

        std::fs::write(out.join(format!("{name}.txt")), text).unwrap();
    }
}

/// A body's facts can be taken back without touching anyone else's: after retracting `consume`,
/// the expressions and references it recorded are gone, inside its own text, and every other
/// one is as it was.
#[test]
fn retracting_a_body_removes_its_facts_only() {
    use jaic::ide::Owner;
    use jaic::sema::ProcId;
    use jaic::source::Span;

    big_stack(|| {
        let entry = repo().join("examples/type-variants/main.jai");
        let (mut compiler, _) = compile(&entry, &entry);
        let find = |c: &Compiler, name: &str| -> ProcId {
            (0..c.pr.procs.len() as u32)
                .map(ProcId)
                .find(|&p| {
                    c.proc(p).name.as_str() == name
                        && c.src.sources.get(c.proc(p).span.file).path.as_file()
                            == Some(entry.as_path())
                })
                .unwrap_or_else(|| panic!("no procedure `{name}`"))
        };
        let (consume, main) = (find(&compiler, "consume"), find(&compiler, "main"));
        let (from, to) = (
            compiler.proc(consume).span.start,
            compiler.proc(main).span.start,
        );
        let file = compiler.proc(consume).span.file;
        let inside = |s: &Span| s.file == file && s.start >= from && s.end <= to;

        type Facts = Vec<(Span, String)>;

        let facts = |c: &Compiler| -> (Facts, Facts) {
            let ide = c.ed.facts().unwrap();
            let mut exprs: Vec<_> = ide
                .expr_spans()
                .map(|s| (s, format!("{:?}", ide.expr(s).unwrap())))
                .collect();
            let refs = ide
                .refs
                .iter()
                .map(|r| (r.span, format!("{r:?}")))
                .collect();

            exprs.sort_by_key(|(s, _)| (s.file.0, s.start, s.end));
            (exprs, refs)
        };
        let (exprs, refs) = facts(&compiler);

        compiler
            .ed
            .facts_mut()
            .unwrap()
            .retract(Owner::Body(consume));
        let (exprs_after, refs_after) = facts(&compiler);

        for (before, after, what) in [
            (&exprs, &exprs_after, "expression"),
            (&refs, &refs_after, "reference"),
        ] {
            let removed: Vec<_> = before.iter().filter(|e| !after.contains(e)).collect();

            assert!(!removed.is_empty(), "no {what} was recorded under the body");
            assert!(
                removed.iter().all(|(s, _)| inside(s)),
                "{what}: {removed:?}"
            );
            assert_eq!(before.len() - removed.len(), after.len(), "{what}");
        }

        // The position index follows: a name inside the body is no longer found there.
        let ide = compiler.ed.facts().unwrap();
        let gone = refs
            .iter()
            .find(|(s, _)| inside(s) && !refs_after.iter().any(|(t, _)| t == s))
            .unwrap()
            .0;

        assert!(ide.refs_at(file, gone.start).iter().all(|r| r.span != gone));
    });
}

/// Calls are kept per owner too: retracting `main` takes back the call it makes and no other.
#[test]
fn retracting_a_body_removes_its_calls() {
    use jaic::ide::Owner;
    use jaic::sema::ProcId;

    big_stack(|| {
        let entry = repo().join("examples/type-variants/main.jai");
        let (mut compiler, _) = compile(&entry, &entry);
        let main = (0..compiler.pr.procs.len() as u32)
            .map(ProcId)
            .find(|&p| {
                compiler.proc(p).name.as_str() == "main"
                    && compiler
                        .src
                        .sources
                        .get(compiler.proc(p).span.file)
                        .path
                        .as_file()
                        == Some(entry.as_path())
            })
            .unwrap();
        let from = compiler.proc(main).span;
        let calls = |c: &Compiler| -> Vec<String> {
            c.ed.facts()
                .unwrap()
                .calls()
                .filter(|call| call.span.file == from.file)
                .map(|call| format!("{call:?}"))
                .collect()
        };
        let before = calls(&compiler);

        compiler.ed.facts_mut().unwrap().retract(Owner::Body(main));
        let after = calls(&compiler);

        assert!(after.len() < before.len(), "{before:?}");
        assert!(after.iter().all(|c| before.contains(c)));
        assert!(
            compiler
                .ed
                .facts()
                .unwrap()
                .calls()
                .all(|c| c.span.file != from.file || c.span.start < from.start)
        );
    });
}

/// Checking a body again leaves the facts as a fresh compile did: retract it, lower it, and the
/// digest (facts, hover and definition answers, errors) is the one it was.
#[test]
fn rechecking_a_body_restores_the_facts() {
    use jaic::sema::ProcId;

    big_stack(|| {
        let naming = Naming {
            root: repo(),
            library: Some(repo().join("stdlib")),
            placed: false,
        };
        let mut checked = 0;

        for example in [
            "examples/type-variants/main.jai",
            "examples/polymorphism/main.jai",
            "examples/using-records/main.jai",
            "examples/basics/main.jai",
            "examples/compile-time-record/main.jai",
            "examples/memory/main.jai",
        ] {
            let entry = repo().join(example);
            let (mut compiler, errors) = compile(&entry, &entry);
            let before = verify::facts_digest(&compiler, &naming, errors.clone());
            let bodies: Vec<ProcId> = (0..compiler.pr.procs.len() as u32)
                .map(ProcId)
                .filter(|&p| {
                    let info = compiler.proc(p);

                    !info.is_poly
                        && info.lit.has_body()
                        && compiler
                            .src
                            .sources
                            .get(info.span.file)
                            .path
                            .as_file()
                            .is_some_and(|f| f.starts_with(entry.parent().unwrap()))
                })
                .collect();

            for id in bodies {
                let name = compiler.proc(id).name.as_str().to_string();

                compiler.ide_recheck_body(id).unwrap_or_else(|e| {
                    panic!("{example}: `{name}` failed again: {}", e.message);
                });
                let after = verify::facts_digest(&compiler, &naming, errors.clone());

                assert!(
                    before == after,
                    "{example}: `{name}` rechecked differs:\n{}",
                    before.diff(&after)
                );
                checked += 1;
            }
        }

        assert!(checked > 0, "no body was rechecked");
    });
}

/// What a failed body reported goes with it: retracting the body takes its errors back, and
/// checking it again reports them once.
#[test]
fn a_rechecked_body_reports_its_errors_once() {
    use jaic::ide::Owner;
    use jaic::sema::{ProcId, ProgramSource};
    use test_support::compiler::bare_compiler;

    big_stack(|| {
        let mut compiler = bare_compiler();

        compiler.ed.record(IdeFacts::new(vec![IdeRoot::Virtual]));
        compiler
            .begin_sources(&[ProgramSource::String(
                "main :: () { x: int = \"text\"; y: int = 1; }\n".into(),
            )])
            .unwrap();
        let _ = compiler.finish_program();
        let messages = |c: &Compiler| -> Vec<String> {
            c.ed.facts()
                .unwrap()
                .errors
                .iter()
                .map(|e| e.message.clone())
                .collect()
        };
        let main = (0..compiler.pr.procs.len() as u32)
            .map(ProcId)
            .find(|&p| compiler.proc(p).name.as_str() == "main")
            .unwrap();
        let first = messages(&compiler);

        assert_eq!(first.len(), 1, "{first:?}");
        compiler.ed.facts_mut().unwrap().retract(Owner::Body(main));
        assert!(messages(&compiler).is_empty());
        let _ = compiler.ide_recheck_body(main);

        assert_eq!(messages(&compiler), first);
    });
}

/// Every plain body of the example programs, replaced by its own text, leaves the facts as
/// they were at the lines and columns the editor shows.
#[test]
fn replacing_bodies_by_themselves_keeps_the_facts() {
    use jaic::ide::Refused;
    use jaic::sema::ProcId;

    big_stack(|| {
        let naming = Naming {
            root: repo(),
            library: Some(repo().join("stdlib")),
            placed: true,
        };
        let (mut replaced, mut refused) = (0, 0);

        for example in [
            "examples/type-variants/main.jai",
            "examples/polymorphism/main.jai",
            "examples/using-records/main.jai",
            "examples/basics/main.jai",
            "examples/compile-time-record/main.jai",
            "examples/memory/main.jai",
        ] {
            let entry = repo().join(example);
            let (mut compiler, errors) = compile(&entry, &entry);
            let before = verify::facts_digest(&compiler, &naming, errors.clone());
            let ids: Vec<ProcId> = (0..compiler.pr.procs.len() as u32)
                .map(ProcId)
                .filter(|&p| {
                    let info = compiler.proc(p);

                    info.lit.has_body()
                        && compiler
                            .src
                            .sources
                            .get(info.span.file)
                            .path
                            .as_file()
                            .is_some_and(|f| f.starts_with(entry.parent().unwrap()))
                })
                .collect();

            for id in ids {
                let name = compiler.proc(id).name.as_str().to_string();
                let body = compiler.proc(id).lit.body_span().unwrap();
                let text = compiler.src.sources.get(body.file).text.clone();

                match compiler.ide_replace_body(id, &text, body.start as usize..body.end as usize) {
                    Ok(_) => replaced += 1,
                    Err(Refused::Syntax) => panic!("{example}: `{name}` did not parse again"),
                    Err(_) => {
                        refused += 1;
                        continue;
                    }
                }

                let after = verify::facts_digest(&compiler, &naming, errors.clone());

                assert!(
                    before == after,
                    "{example}: `{name}` replaced differs:\n{}",
                    before.diff(&after)
                );
            }
        }

        assert!(
            replaced > 0 && refused > 0,
            "{replaced} replaced, {refused} refused"
        );
    });
}

/// `JAIC_REPLACE_BENCH=<entry file>`: the time to check a program as an editor does, then to
/// replace bodies of its own folder one after another, each with a comment line added.
#[test]
#[ignore = "a measurement: set JAIC_REPLACE_BENCH to a program's entry file"]
#[allow(
    clippy::disallowed_methods,
    reason = "a measurement of any program, named by the person running it"
)]
fn replace_body_latency() {
    use std::time::Instant;

    use jaic::sema::ProcId;

    let Some(entry) = std::env::var_os("JAIC_REPLACE_BENCH").map(PathBuf::from) else {
        return;
    };

    big_stack(move || {
        let root = entry.parent().unwrap().to_path_buf();
        let started = Instant::now();
        let (mut compiler, _) = compile(&entry, &root);

        eprintln!("full check: {:?}", started.elapsed());
        let ids: Vec<ProcId> = (0..compiler.pr.procs.len() as u32)
            .map(ProcId)
            .filter(|&p| {
                let info = compiler.proc(p);

                info.lit.has_body()
                    && !info.is_poly
                    && compiler
                        .src
                        .sources
                        .get(info.span.file)
                        .path
                        .as_file()
                        .is_some_and(|f| f.starts_with(&root))
            })
            .collect();
        let step = (ids.len() / 16).max(1);
        let mut times = Vec::new();

        for &id in ids.iter().step_by(step) {
            let body = compiler.proc(id).lit.body_span().unwrap();
            let text = compiler.src.sources.get(body.file).text.clone();
            let (start, end) = (body.start as usize, body.end as usize);
            let edited: Arc<str> = format!(
                "{}{{\n// edited{}{}",
                &text[..start],
                &text[start + 1..end],
                &text[end..]
            )
            .into();
            let started = Instant::now();

            if compiler
                .ide_replace_body(id, &edited, start..end + "\n// edited".len())
                .is_ok()
            {
                times.push(started.elapsed());
            }
        }

        times.sort_unstable();
        let total: std::time::Duration = times.iter().sum();

        eprintln!(
            "{} of {} bodies replaced: mean {:?}, min {:?}, max {:?}",
            times.len(),
            ids.len(),
            total / times.len().max(1) as u32,
            times.first(),
            times.last()
        );
    });
}

/// The compile of `source` as an editor analysis makes it.
fn checked(source: &str) -> Compiler {
    use test_support::compiler::bare_compiler;

    let mut compiler = bare_compiler();

    compiler.ed.record(IdeFacts::new(vec![IdeRoot::Virtual]));
    compiler
        .begin_sources(&[ProgramSource::String(source.into())])
        .unwrap();
    let _ = compiler.finish_program();
    let _ = compiler.ide_check_all();

    compiler.ide_sketch_polymorphs();
    compiler
}

/// Replace the body of `id` by `block`, which `full` (the text after the edit) holds.
fn replace_in(
    compiler: &mut Compiler,
    id: jaic::sema::ProcId,
    full: &str,
    block: &str,
) -> Result<(), jaic::ide::Refused> {
    let at = full.find(block).unwrap();

    compiler
        .ide_replace_body(id, &Arc::from(full), at..at + block.len())
        .map(|_| ())
}

fn proc_named(compiler: &Compiler, name: &str) -> jaic::sema::ProcId {
    (0..compiler.pr.procs.len() as u32)
        .map(jaic::sema::ProcId)
        .find(|&p| compiler.proc(p).name.as_str() == name)
        .unwrap()
}

/// Replacing a body in a finished compile leaves the facts a compile of the edited text has,
/// at the lines and columns the editor shows, whatever the edit does to the lines after it.
#[test]
fn replacing_a_body_matches_a_fresh_compile() {
    const BEFORE: &str = "helper :: (a: int) -> int {\n    b := a * 2;\n    return b + 1;\n}\n\nmain :: () {\n    x := helper(3);\n    y := x + 1;\n}\n\nother :: () -> int {\n    return 7;\n}\n";
    const OLD_HELPER: &str = "{\n    b := a * 2;\n    return b + 1;\n}";
    const HELPER: &str = "{\n    // scaled\n    b := a * 3;\n    c := b + a;\n    return c;\n}";
    const OLD_MAIN: &str = "{\n    x := helper(3);\n    y := x + 1;\n}";
    const MAIN: &str = "{\n    x := helper(3);\n    z := x + other();\n}";
    const SHORTER: &str = "{\n    return a;\n}";

    big_stack(|| {
        let naming = Naming {
            root: repo(),
            library: None,
            placed: true,
        };
        let digest = |c: &Compiler| verify::facts_digest(c, &naming, Vec::new());
        let same = |fresh: &str, c: &Compiler| {
            let (a, b) = (digest(&checked(fresh)), digest(c));

            assert!(a == b, "{}", a.diff(&b));
        };
        let mut compiler = checked(BEFORE);
        let main = proc_named(&compiler, "main");
        let helper = proc_named(&compiler, "helper");

        // A body replaced by itself changes nothing.
        let unchanged = digest(&compiler);

        replace_in(&mut compiler, main, BEFORE, OLD_MAIN).unwrap();
        assert!(
            unchanged == digest(&compiler),
            "{}",
            unchanged.diff(&digest(&compiler))
        );

        let edited = BEFORE.replace(OLD_HELPER, HELPER);

        replace_in(&mut compiler, helper, &edited, HELPER).unwrap();
        same(&edited, &compiler);

        // A body below the first edit, then the first one again.
        let edited = edited.replace(OLD_MAIN, MAIN);

        replace_in(&mut compiler, main, &edited, MAIN).unwrap();
        same(&edited, &compiler);
        let edited = edited.replace(HELPER, SHORTER);

        replace_in(&mut compiler, helper, &edited, SHORTER).unwrap();
        same(&edited, &compiler);
    });
}

/// A body with a syntax error, replaced from the parse made of the text ahead (`EditParse`),
/// leaves the facts and the errors that replacing it with the parse made at the replacement
/// does.
#[test]
fn a_body_with_a_syntax_error_replaced_from_an_early_parse_matches_a_late_one() {
    const BEFORE: &str = "main :: () {\n    x := 1;\n    y := x + 1;\n}\n\nother :: (a: int) -> int {\n    return a + 7;\n}\n";
    const OLD: &str = "{\n    x := 1;\n    y := x + 1;\n}";
    const BROKEN: &str = "{\n    x := 1;\n    y := x + ;\n    z := missing_name;\n    other(\n}";

    big_stack(|| {
        let naming = Naming {
            root: repo(),
            library: None,
            placed: true,
        };
        let digest = |c: &Compiler, errors: Vec<jaic::diagnostics::Diagnostic>| {
            verify::facts_digest(
                c,
                &naming,
                errors.iter().map(|e| format!("{e:?}")).collect(),
            )
        };
        let edited = BEFORE.replace(OLD, BROKEN);
        let at = edited.find(BROKEN).unwrap();
        let text: Arc<str> = Arc::from(edited.as_str());
        let mut made = Vec::new();

        for ahead in [false, true] {
            let mut compiler = checked(BEFORE);
            let main = proc_named(&compiler, "main");
            let parsed = ahead.then(|| jaic::ide::EditParse::of(&text));
            let errors = compiler
                .ide_replace_body_with(main, &text, at..at + BROKEN.len(), parsed)
                .unwrap()
                .errors;

            made.push((digest(&compiler, errors.clone()), errors));
        }

        let (late, early) = (&made[0], &made[1]);

        assert!(late.0 == early.0, "{}", late.0.diff(&early.0));
        assert_eq!(
            format!("{:?}", late.1),
            format!("{:?}", early.1),
            "the errors of the replaced body"
        );
        assert!(!early.1.is_empty());
    });
}

/// A body that failed to check can be replaced by one that passes, one that fails differently,
/// and the other way round, leaving the facts a compile of the edited text has.
#[test]
fn replacing_a_body_that_fails_matches_a_fresh_compile() {
    const GOOD: &str = "{\n    x := 1;\n    y := x + 1;\n    z := 2;\n}";
    const BAD: &str = "{\n    x := 1;\n    y := nothing_here + x;\n    z := 2;\n}";
    const WORSE: &str = "{\n    x := 1;\n    y := x + also_missing;\n    w := other(x);\n}";
    const TAIL: &str = "\n\nother :: (a: int) -> int {\n    return a + 7;\n}\n";

    big_stack(|| {
        let naming = Naming {
            root: repo(),
            library: None,
            placed: true,
        };
        let digest = |c: &Compiler| verify::facts_digest(c, &naming, Vec::new());
        let same = |fresh: &str, c: &Compiler| {
            let (a, b) = (digest(&checked(fresh)), digest(c));

            assert!(a == b, "{}", a.diff(&b));
        };
        let text = |body: &str| format!("main :: () {body}{TAIL}");
        let mut compiler = checked(&text(BAD));
        let main = proc_named(&compiler, "main");
        let errors = replace_errors(&mut compiler, main, &text(GOOD), GOOD);

        assert!(errors.is_empty(), "{errors:?}");
        same(&text(GOOD), &compiler);

        let errors = replace_errors(&mut compiler, main, &text(WORSE), WORSE);

        assert!(!errors.is_empty());
        same(&text(WORSE), &compiler);

        let errors = replace_errors(&mut compiler, main, &text(BAD), BAD);

        assert!(!errors.is_empty());
        same(&text(BAD), &compiler);
    });
}

/// A body with a syntax error is replaced by what an editor's parse of the file reads of it,
/// with the facts and syntax errors a compile of the edited text has; one whose error reaches
/// past the body is refused.
#[test]
fn replacing_a_body_with_a_syntax_error_matches_a_fresh_compile() {
    const GOOD: &str = "{\n    x := 1;\n    y := x + 1;\n    z := 2;\n}";
    const OPEN: &str = "{\n    x := 1;\n    y := (x + 1;\n    z := 2;\n}";
    const HALF: &str = "{\n    x := 1;\n    y := x +;\n    z := y + 2;\n}";
    const COMMENT: &str = "{\n    x := 1;\n    /* y := x + 1;\n    z := 2;\n}";
    const TAIL: &str = "\n\nother :: (a: int) -> int {\n    return a + 7;\n}\n";

    big_stack(|| {
        let naming = Naming {
            root: PathBuf::from("/w"),
            library: None,
            placed: true,
        };
        let placed = |c: &Compiler, errors: &[jaic::diagnostics::Diagnostic]| {
            let mut placed: Vec<String> = errors
                .iter()
                .map(|d| {
                    let (line, col) = c.src.sources.get(d.span.file).line_col(d.span.start);

                    format!("{line}:{col} {}", d.message)
                })
                .collect();

            placed.sort();
            placed
        };
        let same = |fresh: &str, c: &Compiler, errors: &[jaic::diagnostics::Diagnostic]| {
            let (fresh, fresh_errors) = checked_document_errors(fresh);
            let facts = fresh.ed.facts().unwrap();

            assert_eq!(
                placed(c, &c.ed.facts().unwrap().parse_errors),
                placed(&fresh, &facts.parse_errors)
            );
            assert_eq!(placed(c, errors), placed(&fresh, &fresh_errors));

            let (a, b) = (
                verify::facts_digest(&fresh, &naming, Vec::new()),
                verify::facts_digest(c, &naming, Vec::new()),
            );

            assert!(a == b, "{}", a.diff(&b));
        };
        let text = |body: &str| format!("main :: () {body}{TAIL}");
        let mut compiler = checked_document(&text(GOOD));
        let main = proc_named(&compiler, "main");

        for body in [OPEN, HALF, GOOD, HALF] {
            let errors = replace_errors(&mut compiler, main, &text(body), body);

            same(&text(body), &compiler, &errors);
        }

        let full = text(COMMENT);
        let at = full.find(COMMENT).unwrap();

        assert_eq!(
            compiler
                .ide_replace_body(main, &Arc::from(full.as_str()), at..at + COMMENT.len())
                .err(),
            Some(jaic::ide::Refused::Syntax)
        );
    });
}

/// `replace_in`, giving the errors of the new body.
fn replace_errors(
    compiler: &mut Compiler,
    id: jaic::sema::ProcId,
    full: &str,
    block: &str,
) -> Vec<jaic::diagnostics::Diagnostic> {
    let at = full.find(block).unwrap();

    compiler
        .ide_replace_body(id, &Arc::from(full), at..at + block.len())
        .unwrap()
        .errors
}

/// The compile of `text` as the open document `/w/main.jai`, as an editor checks it.
fn checked_document(text: &str) -> Compiler {
    checked_document_errors(text).0
}

/// `checked_document`, with the errors the check reports: the one the compile stopped at,
/// then those of the bodies checked after.
fn checked_document_errors(text: &str) -> (Compiler, Vec<jaic::diagnostics::Diagnostic>) {
    let mut fs = jaic::sema::VirtualFs::default();

    fs.insert("/w/main.jai", text.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    let mut compiler = Compiler::new(options, Arc::new(fs));
    let mut ide =
        IdeFacts::new(vec![IdeRoot::under("/w")]).with_files(vec![PathBuf::from("/w/main.jai")]);

    ide.lint = true;
    compiler.ed.record(ide);
    compiler
        .begin_sources(&[ProgramSource::File(PathBuf::from("/w/main.jai"))])
        .unwrap();
    let mut errors: Vec<_> = compiler
        .finish_program()
        .err()
        .map(|e| *e)
        .into_iter()
        .collect();

    for error in compiler.ide_check_all() {
        if !errors
            .iter()
            .any(|e| e.span == error.span && e.message == error.message)
        {
            errors.push(error);
        }
    }

    compiler.ide_sketch_polymorphs();
    (compiler, errors)
}

/// The edits since the last rebase, to map offsets of the file and of each body's segment
/// (each holding the whole text when its body was replaced) to the text now.
#[derive(Default)]
struct Edits {
    file: Option<jaic::source::FileId>,
    /// Per replacement: its segment, the range of the text before it that it replaced, and
    /// the length of the new body.
    done: Vec<(jaic::source::FileId, std::ops::Range<u32>, u32)>,
}

impl Edits {
    /// Replace the body of `name` in `compiler`, whose document reads `before`, by `new`, and
    /// return the text after.
    fn replace(
        &mut self,
        compiler: &mut Compiler,
        name: &str,
        before: &str,
        old: &str,
        new: &str,
    ) -> String {
        let at = before.find(old).unwrap();
        let after = format!("{}{new}{}", &before[..at], &before[at + old.len()..]);
        let id = proc_named(compiler, name);

        self.file.get_or_insert(compiler.proc(id).span.file);
        compiler
            .ide_replace_body(id, &Arc::from(after.as_str()), at..at + new.len())
            .unwrap();
        let segment = jaic::source::FileId(compiler.src.sources.len() as u32 - 1);

        self.done.push((
            segment,
            at as u32..(at + old.len()) as u32,
            new.len() as u32,
        ));
        after
    }

    /// Where `offset` of `file` is in the text now.
    fn to_doc(&self, file: jaic::source::FileId, offset: u32) -> Option<u32> {
        // The edits after the text `file` reads: all of them for the file, the later ones
        // for a segment.
        let later = if Some(file) == self.file {
            0
        } else {
            self.done.iter().position(|(s, ..)| *s == file)? + 1
        };
        let mut offset = offset;

        for (_, range, len) in &self.done[later..] {
            if offset >= range.end {
                offset = offset - (range.end - range.start) + len;
            } else if offset > range.start {
                return None;
            }
        }

        Some(offset)
    }

    /// Move the compile's spans to `text` and start over.
    fn rebase(&mut self, compiler: &mut Compiler, text: &str) {
        let file = self.file.unwrap();

        compiler
            .ide_rebase_file(file, Arc::from(text), &|f, o| self.to_doc(f, o))
            .unwrap();
        self.done.clear();
    }
}

/// Rebasing a compile whose bodies were replaced leaves the facts a fresh compile of the text
/// has, at the same byte offsets, whether one body or several were replaced since the last
/// rebase; and replacing bodies keeps working afterwards.
#[test]
fn rebasing_matches_a_fresh_compile() {
    const BEFORE: &str = "helper :: (a: int) -> int {\n    b := a * 2;\n    return b + 1;\n}\n\nmain :: () {\n    x := helper(3);\n    y := x + 1;\n}\n\nother :: () -> int {\n    return 7;\n}\n";
    const OLD_HELPER: &str = "{\n    b := a * 2;\n    return b + 1;\n}";
    const HELPER: &str = "{\n    // scaled\n    b := a * 3;\n    c := b + a;\n    return c;\n}";
    const OLD_MAIN: &str = "{\n    x := helper(3);\n    y := x + 1;\n}";
    const MAIN: &str = "{\n    x := helper(3);\n    z := x + other();\n}";
    const SHORTER: &str = "{\n    return a;\n}";
    const BROKEN: &str = "{\n    x := helper(3);\n    z := x + missing;\n}";

    big_stack(|| {
        let naming = Naming {
            root: PathBuf::from("/w"),
            library: None,
            placed: false,
        };
        let digest = |c: &Compiler| verify::facts_digest(c, &naming, Vec::new());
        let same = |fresh: &str, c: &Compiler| {
            let (a, b) = (digest(&checked_document(fresh)), digest(c));

            assert!(a == b, "{}", a.diff(&b));
        };
        let mut compiler = checked_document(BEFORE);
        let mut edits = Edits::default();

        // One body, then the one below it.
        let text = edits.replace(&mut compiler, "helper", BEFORE, OLD_HELPER, HELPER);

        edits.rebase(&mut compiler, &text);
        same(&text, &compiler);
        let text = edits.replace(&mut compiler, "main", &text, OLD_MAIN, MAIN);

        edits.rebase(&mut compiler, &text);
        same(&text, &compiler);

        // Two bodies, the second one twice, then one rebase.
        let text = edits.replace(&mut compiler, "helper", &text, HELPER, SHORTER);
        let text = edits.replace(&mut compiler, "main", &text, MAIN, BROKEN);
        let text = edits.replace(&mut compiler, "main", &text, BROKEN, OLD_MAIN);

        edits.rebase(&mut compiler, &text);
        same(&text, &compiler);

        // A body that fails.
        let text = edits.replace(&mut compiler, "main", &text, OLD_MAIN, BROKEN);

        edits.rebase(&mut compiler, &text);
        same(&text, &compiler);
    });
}
