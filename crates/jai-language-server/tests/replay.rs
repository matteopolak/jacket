//! Edit-script replay: real edit sequences (typing a statement, flipping compile-time code,
//! editing a loaded file, renaming a declaration, deleting and undoing) are applied to one
//! long-lived session, and after every step its digest equals that of a session opened fresh on
//! the same texts. The digest (`jaic::ide::verify`) holds the diagnostics, the facts the compiler
//! recorded, and the hover and definition answers at every name, all sorted by position.
//!
//! This is the safety net for anything that reuses or patches an earlier compile (the kept
//! compiles, last-good answers moved through a `DocMap`, per-body re-checks). Add a script for the
//! next kind of edit that code handles.
use std::collections::BTreeMap;
use std::path::PathBuf;

use jai_language_server::{DocumentUri, Range, Session, Stage, TextChange};
use jaic::ide::verify::{Digest, Naming};
use test_support::lsp::{position, uri_of, workspace_session};
use test_support::tmp::TempDir;

/// Runs `body` on a thread with the stack the language server's compiler thread has.
fn on_big_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(1 << 29)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap();
}

/// One document the replay has open.
struct Doc {
    uri: DocumentUri,
    text: String,
    version: i32,
}

/// A long-lived session over a project folder, and the means to compare it with fresh ones.
struct Replay {
    dir: TempDir,
    session: Session,
    docs: BTreeMap<&'static str, Doc>,
    /// Requests may not compile: answers come from the last compile until the check runs.
    deferred: bool,
    steps: usize,
}

impl Replay {
    /// A project of `files`, with those named in `open` open in the session.
    fn start(files: &[(&str, &str)], open: &[&'static str], deferred: bool) -> Self {
        let dir = test_support::tmp::TempDir::new("replay");

        dir.write_all(files);
        let session = workspace_session(&dir);

        session.defer_compiles(deferred);
        let mut replay = Self {
            dir,
            session,
            docs: BTreeMap::new(),
            deferred,
            steps: 0,
        };

        for &name in open {
            replay.open(name);
        }

        replay
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn open(&mut self, name: &'static str) {
        let text = std::fs::read_to_string(self.path(name)).unwrap();
        let uri = uri_of(&self.path(name));

        self.session.open(uri.clone(), 1, text.clone()).unwrap();
        self.docs.insert(
            name,
            Doc {
                uri,
                text,
                version: 1,
            },
        );
    }

    fn close(&mut self, name: &'static str) {
        let doc = self.docs.remove(name).unwrap();

        self.session.close(&doc.uri).unwrap();
    }

    /// The document `name` becomes `text`, sent as the one edit an editor would send: what lies
    /// between the common prefix and suffix is replaced.
    fn set(&mut self, name: &'static str, text: &str) {
        let doc = self.docs.get_mut(name).unwrap();
        let old = doc.text.as_bytes();
        let prefix = old
            .iter()
            .zip(text.as_bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let prefix = (0..=prefix)
            .rev()
            .find(|&n| doc.text.is_char_boundary(n) && text.is_char_boundary(n))
            .unwrap();
        let limit = old.len().min(text.len()) - prefix;
        let suffix = old
            .iter()
            .rev()
            .zip(text.as_bytes().iter().rev())
            .take(limit)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = (0..=suffix)
            .rev()
            .find(|&n| {
                doc.text.is_char_boundary(old.len() - n) && text.is_char_boundary(text.len() - n)
            })
            .unwrap();
        let (from, to) = (prefix, old.len() - suffix);
        let change = TextChange {
            range: Some(Range {
                start: position(&doc.text, from),
                end: position(&doc.text, to),
            }),
            range_length: None,
            text: text[prefix..text.len() - suffix].to_string(),
        };

        doc.version += 1;
        self.session
            .change(&doc.uri, doc.version, &[change])
            .unwrap();
        doc.text = text.to_string();
    }

    /// A file that is not open changes on disk, and the watcher says so.
    fn write_disk(&mut self, name: &str, text: &str) {
        let path = self.dir.write(name, text);

        self.session.file_changed(&path, false);
    }

    fn naming(&self) -> Naming {
        Naming {
            root: self.dir.path().to_path_buf(),
            library: Some(test_support::lsp::stdlib()),
            placed: false,
        }
    }

    /// Everything `session` answers for its open documents.
    fn digest(&self, session: &Session, docs: &BTreeMap<&'static str, Doc>) -> Digest {
        let mut sections: Vec<(String, Vec<String>)> = Vec::new();
        let (mut diagnostics, mut hovers, mut definitions) = (vec![], vec![], vec![]);

        for (name, doc) in docs {
            for at in identifier_starts(&doc.text) {
                let p = position(&doc.text, at);

                if let Ok(Some(h)) = session.hover(&doc.uri, p) {
                    hovers.push(format!("{name}:{at} {:?} {}", h.range, h.contents.value));
                }

                if let Ok(found) = session.definition(&doc.uri, p) {
                    definitions.push(format!("{name}:{at} {found:?}"));
                }
            }
        }

        // The compile the requests above did or did not make; diagnostics always run it.
        for (name, doc) in docs {
            for d in session.diagnostics(&doc.uri).unwrap() {
                diagnostics.push(format!("{name} {d:?}"));
            }

            if let Some(facts) = session.fact_digest(&doc.uri, &self.naming()).unwrap() {
                sections.extend(
                    facts
                        .sections
                        .into_iter()
                        .map(|(section, lines)| (format!("{name} {section}"), lines)),
                );
            }
        }

        for (section, mut lines) in [
            ("diagnostics", diagnostics),
            ("session hovers", hovers),
            ("session definitions", definitions),
        ] {
            lines.sort_unstable();
            sections.push((section.to_string(), lines));
        }

        Digest {
            sections,
        }
    }

    /// A session opened on the current texts, as a restarted editor would have it.
    fn fresh(&self) -> (Session, BTreeMap<&'static str, Doc>) {
        let mut session = workspace_session(&self.dir);
        let mut docs = BTreeMap::new();

        for (&name, doc) in &self.docs {
            session.open(doc.uri.clone(), 1, doc.text.clone()).unwrap();
            docs.insert(
                name,
                Doc {
                    uri: doc.uri.clone(),
                    text: doc.text.clone(),
                    version: 1,
                },
            );
        }

        (session, docs)
    }

    /// What the first publication after an edit (the compile's findings) says, sorted. A
    /// session that kept its compile and replaced the edited body in it says what a fresh one
    /// says, and does not need its program checked again.
    fn compile_stage(&self, session: &Session) -> Vec<String> {
        let mut lines: Vec<String> = session
            .staged_unless_interrupted(Stage::Compile)
            .expect("not interrupted")
            .into_iter()
            .flat_map(|(uri, _, found)| found.into_iter().map(move |d| format!("{uri} {d:?}")))
            .collect();

        lines.sort_unstable();
        lines
    }

    /// Everything an editor asks for in the round after an edit: `digest`'s answers, and
    /// references and completion at every name, signature help in every call, the semantic
    /// tokens, the inlay hints and the code actions of each document and of each diagnostic.
    fn round(&self, session: &Session, docs: &BTreeMap<&'static str, Doc>) -> Digest {
        // The publication after the edit compiles what it must; then, as the server runs (see
        // `main.rs`), a request never compiles, and what it would compile for (completion's
        // ranking by expected type) waits for idle time.
        for doc in docs.values() {
            session.diagnostics(&doc.uri).unwrap();
        }

        session.defer_compiles(true);
        let mut digest = self.digest(session, docs);
        let (mut references, mut completions, mut signatures, mut tokens) =
            (vec![], vec![], vec![], vec![]);
        let (mut hints, mut actions) = (vec![], vec![]);

        for (name, doc) in docs {
            let whole = Range {
                start: position(&doc.text, 0),
                end: position(&doc.text, doc.text.len()),
            };

            for at in identifier_starts(&doc.text) {
                let p = position(&doc.text, at);

                if let Ok(found) = session.references(&doc.uri, p, true) {
                    references.push(format!("{name}:{at} {found:?}"));
                }

                if let Ok(list) = session.completion(&doc.uri, p) {
                    let mut labels: Vec<String> = list
                        .items
                        .iter()
                        .map(|i| {
                            format!(
                                "{}:{:?}:{}:{:?}:{:?}:{:?}",
                                i.label,
                                i.kind,
                                i.detail,
                                i.insert_text,
                                i.replace,
                                i.additional_edits
                            )
                        })
                        .collect();

                    labels.sort_unstable();
                    completions.push(format!("{name}:{at} {labels:?}"));
                }
            }

            for (at, _) in doc.text.match_indices(['(', ',']) {
                let p = position(&doc.text, at + 1);

                if let Ok(Some(help)) = session.signature_help(&doc.uri, p) {
                    signatures.push(format!("{name}:{at} {help:?}"));
                }
            }

            tokens.push(format!("{name} {:?}", session.semantic_tokens(&doc.uri)));
            hints.push(format!("{name} {:?}", session.inlay_hints(&doc.uri, whole)));
            actions.push(format!(
                "{name} {:?}",
                session.code_actions(&doc.uri, whole)
            ));

            for d in session.diagnostics(&doc.uri).unwrap() {
                actions.push(format!(
                    "{name} {:?} {:?}",
                    d.range,
                    session.code_actions(&doc.uri, d.range)
                ));
            }
        }

        for (section, mut lines) in [
            ("references", references),
            ("completion", completions),
            ("signature help", signatures),
            ("semantic tokens", tokens),
            ("inlay hints", hints),
            ("code actions", actions),
        ] {
            lines.sort_unstable();
            digest.sections.push((section.to_string(), lines));
        }

        session.defer_compiles(false);
        digest
    }

    /// The first publication, then the whole round, equal a fresh session's. Returns how many
    /// programs the session compiled for the two.
    fn check_round(&mut self, step: &str) -> usize {
        let before = self.session.compile_counts().0;

        self.check_compile_stage(step);
        let actual = self.round(&self.session, &self.docs);
        let compiled = self.session.compile_counts().0 - before;
        let (fresh, docs) = self.fresh();
        let expected = self.round(&fresh, &docs);

        assert!(
            actual == expected,
            "step {} ({step}) round differs from a fresh session:\n{}",
            self.steps,
            actual.diff(&expected)
        );
        compiled
    }

    /// The first publication's check findings equal a fresh session's, without the exact
    /// checks `check` makes (which would give the session a new compile to replace bodies in).
    /// Its lint-pass findings (`jailint`'s rules and the meaning rules it runs) are left out: they are the ones last published, moved (`carried_lints`), and a
    /// fresh session published none. Returns how many programs the session compiled to answer.
    fn check_compile_stage(&mut self, step: &str) -> usize {
        self.steps += 1;

        let checks = |mut lines: Vec<String>| {
            let pass = |l: &str| {
                l.contains("code: Rule(")
                    && (l.contains("owner: Jailint")
                        || jaic::meaning::rules::RULES
                            .iter()
                            .any(|r| l.contains(&format!("name: \"{}\"", r.name))))
            };

            lines.retain(|l| !pass(l));
            lines
        };
        let before = self.session.compile_counts().0;
        let actual = checks(self.compile_stage(&self.session));
        let compiled = self.session.compile_counts().0 - before;
        let (fresh, _) = self.fresh();
        let expected = checks(self.compile_stage(&fresh));

        assert!(
            actual == expected,
            "step {} ({step}) first publication differs from a fresh session:
{actual:#?}
vs
{expected:#?}",
            self.steps
        );
        compiled
    }

    /// The session answers as a fresh one does. With requests not compiling, the answers asked
    /// for first come from the last compile and only have to be given; the check then runs.
    fn check(&mut self, step: &str) {
        self.steps += 1;

        if self.deferred {
            for doc in self.docs.values() {
                for at in identifier_starts(&doc.text) {
                    let p = position(&doc.text, at);

                    let _ = self.session.hover(&doc.uri, p);
                    let _ = self.session.definition(&doc.uri, p);
                }
            }

            while self.session.warm_pending().is_some() {}
        }

        let actual = self.digest(&self.session, &self.docs);
        let (fresh, docs) = self.fresh();
        let expected = self.digest(&fresh, &docs);

        assert!(
            actual == expected,
            "step {} ({step}) differs from a fresh session:\n{}",
            self.steps,
            actual.diff(&expected)
        );
    }
}

/// Where each identifier of `text` starts.
fn identifier_starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut previous = ' ';

    for (at, c) in text.char_indices() {
        let part = c.is_alphanumeric() || c == '_';

        if part && !(previous.is_alphanumeric() || previous == '_') && !c.is_ascii_digit() {
            starts.push(at);
        }

        previous = c;
    }

    starts
}

/// Types `typed` into `text` at `marker` (replacing the marker) one character at a time.
fn typing<'a>(text: &'a str, marker: &'a str, typed: &'a str) -> impl Iterator<Item = String> + 'a {
    let at = text.find(marker).expect("marker in text");

    (0..=typed.len())
        .filter(|&n| typed.is_char_boundary(n))
        .map(move |n| {
            format!(
                "{}{}{}",
                &text[..at],
                &typed[..n],
                &text[at + marker.len()..]
            )
        })
}

const MAIN: &str = r#"#import "Basic";
#load "lib.jai";

Point :: struct { x: int; y: int; }

add :: (a: int, b: int) -> int { return a + b; }

scale :: (p: Point, k: int) -> Point {
    r := p;
    r.x *= k;
    r.y *= k;
    return r;
}

identity :: (x: $T) -> T { return x; }

LIMIT :: #run add(2, 3);

main :: () {
    p := Point.{1, 2};
    q := scale(p, add(1, LIMIT));
    z := identity(q.x);
    w := helper(z);
    //@here
    print("%\n", w);
}
"#;

const LIB: &str = r"helper :: (n: int) -> int {
    total := n;
    total += 1;
    return total;
}

Shape :: enum { circle; square; }

area :: (s: Shape) -> int {
    if s == .circle return 3;
    return 4;
}
";

fn files() -> [(&'static str, &'static str); 2] {
    [("main.jai", MAIN), ("lib.jai", LIB)]
}

#[test]
fn typing_in_a_body_and_deleting_it_again() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai"], false);

        r.check("opened");

        for state in typing(MAIN, "//@here", "v := add(p.x, z) + w;") {
            r.set("main.jai", &state);
            r.check("typing");
        }

        // Undo to the original, one step.
        r.set("main.jai", MAIN);
        r.check("undo");
    });
}

/// Deleting the only call to a library procedure leaves the compile as one that never called it:
/// the library bodies only that call needed are not checked.
#[test]
fn deleting_the_last_call_to_a_library_procedure() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai"], false);

        r.check("opened");
        r.set("main.jai", &MAIN.replace("    print(\"%\\n\", w);\n", ""));
        r.check("print deleted");
        r.set("main.jai", MAIN);
        r.check("print back");
    });
}

/// The types the inferred members (`.UTC`) of those library bodies were expected to have go with
/// the call.
#[test]
fn deleting_the_last_call_forgets_what_its_members_were_expected_to_be() {
    on_big_stack(|| {
        let calling = "#import \"Basic\";\n\nmain :: () {\n    c := to_calendar(current_time_consensus(), .LOCAL);\n}\n";
        let mut r = Replay::start(&[("main.jai", calling)], &["main.jai"], false);

        r.check("opened");
        r.set("main.jai", "#import \"Basic\";\n\nmain :: () {\n}\n");
        r.check("call deleted");
    });
}

/// The same without checking the program again: the library bodies the deleted call needed go
/// back to unchecked in the kept compile, and are checked again when the call comes back.
#[test]
fn deleting_the_last_call_to_a_library_procedure_keeps_the_compile() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai"], false);
        let mended = MAIN.replace("//@here", "// here");

        r.set("main.jai", &mended);
        r.check_compile_stage("a first edit");

        let without = mended.replace("    print(\"%\\n\", w);\n", "");

        r.set("main.jai", &without);
        assert_eq!(r.check_compile_stage("print deleted"), 0);
        r.check("print deleted, all of it");
        r.set("main.jai", &mended);
        assert_eq!(r.check_compile_stage("print back"), 0);
        r.check("print back, all of it");
    });
}

#[test]
fn compile_time_code_edits() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai"], false);
        let mut text = MAIN.to_string();

        for step in [
            ("LIMIT :: #run add(2, 3);", "LIMIT :: #run add(2, 4);"),
            ("LIMIT :: #run add(2, 4);", "LIMIT :: #run add(2, nothing);"),
            ("LIMIT :: #run add(2, nothing);", "LIMIT :: 7;"),
            (
                "//@here",
                "#if LIMIT > 5 { extra := 1; } else { extra := 2.0; }",
            ),
            ("#if LIMIT > 5", "#if LIMIT > 9"),
            (
                "#if LIMIT > 9 { extra := 1; } else { extra := 2.0; }",
                "#insert \"inserted := 3;\";",
            ),
        ] {
            text = text.replacen(step.0, step.1, 1);
            r.set("main.jai", &text);
            r.check(step.1);
        }

        r.set("main.jai", MAIN);
        r.check("undo to the original");
    });
}

#[test]
fn edits_to_a_loaded_file() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai", "lib.jai"], false);

        r.check("both open");

        // Body of a loaded procedure, typed.
        for state in typing(LIB, "total += 1;", "total += n * 2;") {
            r.set("lib.jai", &state);
            r.check("typing in lib");
        }

        // Its signature, which the loading file calls.
        let renamed = LIB.replace("helper :: (n: int)", "helper :: (n: float)");

        r.set("lib.jai", &renamed);
        r.check("parameter type changed");
        r.set("lib.jai", LIB);
        r.check("signature restored");

        // The loaded file closes and then changes on disk.
        r.close("lib.jai");
        r.check("lib closed");
        r.write_disk("lib.jai", &LIB.replace("total += 1;", "total += 2;"));
        r.check("lib changed on disk");
        r.write_disk("lib.jai", LIB);
        r.check("lib restored on disk");
    });
}

#[test]
fn declaration_edits_deletes_and_undo() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai"], false);
        let mut text = MAIN.to_string();

        for (from, to) in [
            ("add :: (a: int, b: int)", "plus :: (a: int, b: int)"),
            ("plus :: (a: int, b: int)", "add :: (a: int, b: int)"),
            (
                "Point :: struct { x: int; y: int; }",
                "Point :: struct { x: int; y: int; z: int; }",
            ),
            ("z: int; }", "z: float; }"),
            (
                "identity :: (x: $T) -> T { return x; }",
                "identity :: (x: $T, y: $U) -> T { return x; }",
            ),
        ] {
            text = text.replacen(from, to, 1);
            r.set("main.jai", &text);
            r.check(to);
        }

        // Delete a procedure outright, then bring it back.
        let before = text.clone();
        let from = text.find("scale ::").unwrap();
        let to = text.find("identity ::").unwrap();

        text.replace_range(from..to, "");
        r.set("main.jai", &text);
        r.check("scale deleted");
        r.set("main.jai", &before);
        r.check("scale restored");

        // The whole body of main goes.
        let body = before.find("main :: () {").unwrap();

        r.set("main.jai", &before[..body]);
        r.check("main deleted");
        r.set("main.jai", &before);
        r.check("main restored");
    });
}

#[test]
fn answers_moved_from_the_last_compile_until_the_check_runs() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai", "lib.jai"], true);

        r.check("opened");

        for state in typing(MAIN, "//@here", "u := add(w, 1);") {
            r.set("main.jai", &state);
            r.check("typing while requests do not compile");
        }

        let broken = MAIN.replace("add(1, LIMIT)", "add(1, )");

        r.set("main.jai", &broken);
        r.check("a statement that does not parse");
        r.set("main.jai", MAIN);
        r.check("repaired");
        r.set(
            "lib.jai",
            &LIB.replace("total += 1;", "total += 1; total *= 2;"),
        );
        r.check("loaded file edited");
    });
}

/// The digest is not empty and moves with the text: a check that compares two empty digests
/// would pass for any bug.
#[test]
fn the_digest_sees_the_text() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai"], false);
        let before = r.digest(&r.session, &r.docs);
        let count = |digest: &Digest, name: &str| {
            digest
                .sections
                .iter()
                .find(|(n, _)| n.ends_with(name))
                .map_or(0, |(_, lines)| lines.len())
        };

        for section in [
            "refs",
            "exprs",
            "calls",
            "hovers",
            "definitions",
            "session hovers",
        ] {
            assert!(
                count(&before, section) > 5,
                "{section}: {}",
                count(&before, section)
            );
        }

        let edited = MAIN.replace("//@here", "extra := add(1, 2);");

        r.set("main.jai", &edited);
        let after = r.digest(&r.session, &r.docs);

        assert_ne!(before, after);
        assert!(count(&after, "refs") > count(&before, "refs"));
    });
}

/// Edits inside procedure bodies, one after another, each followed by a whole round of requests:
/// the session replaces each body in the compile it kept, and no request checks the program again.
#[test]
fn body_edits_replace_the_body_in_the_kept_compile() {
    on_big_stack(|| {
        let mut r = Replay::start(&files(), &["main.jai", "lib.jai"], false);

        r.check("opened");

        // Typing in one body, a type error that appears and goes away.
        for state in typing(MAIN, "//@here", "v : string = add(p.x, z);") {
            r.set("main.jai", &state);
            // A half-typed statement does not parse: the program is checked again.
            r.check_round("typing in main");
        }

        r.set("main.jai", MAIN);
        assert_eq!(r.check_round("undo"), 0, "undo compiled");

        // An edit in a body after an earlier one moved the code between them.
        let longer = MAIN.replace(
            "//@here",
            "extra := 1000000 + p.x + p.y;\n    other := extra * 2;",
        );

        r.set("main.jai", &longer);
        assert_eq!(
            r.check_round("first body grows"),
            0,
            "first body grows compiled"
        );

        let again = longer.replace("w := helper(z);", "w := helper(z) + undefined_name;");

        r.set("main.jai", &again);
        assert_eq!(
            r.check_round("error after the grown body"),
            0,
            "error after the grown body compiled"
        );
        r.set("main.jai", &longer);
        assert_eq!(r.check_round("error fixed"), 0, "error fixed compiled");

        // Code that never runs, and an edit in a body in front of one replaced earlier: what
        // the later body points at moved with it.
        let dead = longer.replace(
            "    print(\"%\\n\", w);",
            "    return;\n    print(\"%\\n\", w);",
        );

        r.set("main.jai", &dead);
        assert_eq!(
            r.check_round("unreachable code"),
            0,
            "unreachable code compiled"
        );

        assert!(
            r.compile_stage(&r.session)
                .iter()
                .any(|l| l.contains("unreachable_statements")),
            "the dead code is reported"
        );

        let earlier = dead.replace("    r.y *= k;", "    r.y *= k;\n    r.y += 0;");

        r.set("main.jai", &earlier);
        assert_eq!(r.check_round("body in front"), 0, "body in front compiled");

        let both = earlier.replace("return;\n    print", "return 7;\n    print");

        r.set("main.jai", &both);
        assert_eq!(
            r.check_round("error after a moved body"),
            0,
            "error after a moved body compiled"
        );

        // One change that spans two bodies: the program is checked again.
        r.set("main.jai", &longer);
        r.check_round("back to the long text");

        // The loaded file, whose bodies sit after main's in the program.
        let lib = LIB.replace("total += 1;", "total += \"x\";");

        r.set("lib.jai", &lib);
        assert_eq!(r.check_round("error in lib"), 0, "error in lib compiled");
        r.set("lib.jai", LIB);
        assert_eq!(r.check_round("lib fixed"), 0, "lib fixed compiled");

        r.check("ends the same as a fresh session");
    });
}

/// Taking out the last use of a polymorphic instance leaves the compile as one that never made
/// it: the instance's facts are gone, and a procedure left with no instance is sketched.
#[test]
fn taking_out_the_last_use_of_a_polymorphic_instance() {
    let prelude = "#import \"Basic\";\n\
        ident :: (x: $T) -> T {\n    y := x;\n    return y;\n}\n";
    let user = "user :: () -> s64 {\n    return ident(5);\n}\n";
    let main = "main :: () {\n    print(\"%\\n\", 1);\n}\n";
    let with = format!("{prelude}{user}{main}");
    let without = format!("{prelude}{main}");

    on_big_stack(move || {
        let mut r = Replay::start(&[("main.jai", &with)], &["main.jai"], false);

        r.check("opened");
        r.set("main.jai", &without);
        r.check("the only caller taken out");
        r.set("main.jai", &with);
        r.check("the caller typed back");
        r.set("main.jai", &without);
        r.check("the caller taken out again");
    });
}
