//! Ours: editor (IDE) facts and lookups of jaic
use std::sync::Arc;

use jaic::ast;
use jaic::ide::{DeclarationEdit, DeclarationRefused, DeclarationsEdited, IdeFacts, IdeRoot};
use jaic::sema::value::ProcId;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::{FileId, SourcePath, Span};

/// A program compiled the way an editor analysis does, with the facts recorded.
struct Program {
    compiler: Compiler,
    file: FileId,
    text: Arc<str>,
    _dir: test_support::TempDir,
}

impl Program {
    fn new(source: &str) -> Self {
        let dir = test_support::TempDir::new("declaration-edits");
        let entry = dir.join("program.jai");
        let stdlib = test_support::repo::root().join("stdlib");
        let mut options = Options::host();

        std::fs::write(&entry, source).unwrap();
        options.import_paths = vec![stdlib.clone()];
        options.set_stdlib(&NativeFs, &stdlib);
        let mut compiler = Compiler::new(options, Arc::new(NativeFs));

        compiler
            .ed
            .record(IdeFacts::new(vec![IdeRoot::under(&dir)]));
        // A program with an error is one an edit can mend.
        let _ = compiler
            .begin_sources(&[ProgramSource::File(entry.clone())])
            .and_then(|()| compiler.finish_program());
        let _ = compiler.ide_check_all();

        let file = compiler
            .src
            .files
            .iter()
            .find(|f| matches!(&f.path, SourcePath::File(p) if p.ends_with("program.jai")))
            .unwrap()
            .id;

        Self {
            compiler,
            file,
            text: source.into(),
            _dir: dir,
        }
    }

    /// The statement of `text` that begins with `start`.
    fn statement(&self, text: &str, start: &str) -> Arc<ast::Stmt> {
        let at = text.find(start).unwrap();
        let end = at + text[at..].find('\n').unwrap_or(text.len() - at);
        let text: Arc<str> = text.into();

        Arc::new(jaic::parser::parse_decl_range(self.file, &text, at..end, None).unwrap())
    }

    fn declaration_span(&self, start: &str) -> Span {
        match &self.statement(&self.text, start).kind {
            ast::StmtKind::Decl(decl) => decl.span,
            _ => unreachable!(),
        }
    }

    fn proc_named(&self, name: &str) -> ProcId {
        self.compiler
            .pr
            .iter()
            .find_map(|(id, p)| (p.name.as_str() == name).then_some(id))
            .unwrap_or_else(|| panic!("no procedure {name}"))
    }

    fn add(&mut self, text: &str, start: &str) -> DeclarationsEdited {
        let stmt = self.statement(text, start);

        self.compiler
            .ide_edit_declarations(&[DeclarationEdit {
                file: self.file,
                removed: None,
                added: Some((stmt, ast::ScopeKind::Export)),
            }])
            .unwrap()
    }
}

const PROGRAM: &str = "\
f :: (a: s64) -> s64 { return a; }
g :: () -> s64 { return 1; }
h :: () -> s64 { return f(1); }
k :: () -> s64 { return g(); }
main :: () { h(); k(); }
";

/// A procedure added to an overload set checks again the bodies that call one of its overloads,
/// and no other.
#[test]
fn adding_an_overload_checks_the_bodies_that_call_its_name() {
    let mut program = Program::new(PROGRAM);
    let (h, k, g, main) = (
        program.proc_named("h"),
        program.proc_named("k"),
        program.proc_named("g"),
        program.proc_named("main"),
    );
    let edited = program.add("f :: (a: float) -> float { return a; }", "f :: (a: float)");

    assert!(edited.bodies.contains(&h), "{:?}", edited.bodies);

    for untouched in [k, g, main] {
        assert!(!edited.bodies.contains(&untouched), "{:?}", edited.bodies);
    }

    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
}

/// A name nothing looked up checks no body again.
#[test]
fn adding_an_unrelated_name_checks_no_body() {
    let mut program = Program::new(PROGRAM);
    let edited = program.add("unrelated :: () {}\n", "unrelated :: ");

    assert!(edited.bodies.is_empty(), "{:?}", edited.bodies);
    assert!(edited.errors.is_empty());
}

/// A procedure nothing calls is checked all the same, as a fresh check of the program does: its
/// errors are the edit's.
#[test]
fn a_declaration_nothing_uses_is_checked_when_it_is_added() {
    let mut program = Program::new(PROGRAM);
    let edited = program.add("lonely :: () { x: s64 = \"text\"; }\n", "lonely :: ");

    assert!(edited.bodies.is_empty(), "{:?}", edited.bodies);
    assert!(
        edited.errors.iter().any(|e| e.message.contains("s64")),
        "{:?}",
        edited.errors
    );
}

/// A body that failed on a missing name is checked again when the name is declared.
#[test]
fn declaring_a_missing_name_mends_the_body_that_missed_it() {
    let mut program = Program::new("main :: () { later(); }\n");
    let main = program.proc_named("main");
    let edited = program.add("later :: () {}\n", "later :: ");

    assert!(edited.bodies.contains(&main), "{:?}", edited.bodies);
    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
}

/// Removing a declaration checks again the bodies that used it, which now miss the name.
#[test]
fn removing_a_declaration_checks_its_dependents() {
    let mut program = Program::new(PROGRAM);
    let (k, h) = (program.proc_named("k"), program.proc_named("h"));
    let removed = program.declaration_span("g :: ");
    let edited = program
        .compiler
        .ide_edit_declarations(&[DeclarationEdit {
            file: program.file,
            removed: Some(removed),
            added: None,
        }])
        .unwrap();

    assert!(edited.bodies.contains(&k), "{:?}", edited.bodies);
    assert!(!edited.bodies.contains(&h), "{:?}", edited.bodies);
    assert!(!edited.errors.is_empty(), "k now calls a name that is gone");
}

/// Replacing a declaration checks again its dependents, against the new one.
#[test]
fn replacing_a_declaration_checks_its_dependents_against_the_new_one() {
    let mut program = Program::new(PROGRAM);
    let (k, h) = (program.proc_named("k"), program.proc_named("h"));
    let removed = program.declaration_span("g :: ");
    let stmt = program.statement("g :: () -> s64 { return 2; }", "g :: ");
    let edited = program
        .compiler
        .ide_edit_declarations(&[DeclarationEdit {
            file: program.file,
            removed: Some(removed),
            added: Some((stmt, ast::ScopeKind::Export)),
        }])
        .unwrap();

    assert!(edited.bodies.contains(&k), "{:?}", edited.bodies);
    assert!(!edited.bodies.contains(&h), "{:?}", edited.bodies);
    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
}

#[test]
fn an_edit_that_is_not_a_declaration_or_names_nothing_is_refused() {
    let mut program = Program::new(PROGRAM);
    let stmt = program.statement("#assert(true);", "#assert");
    let refused = program.compiler.ide_edit_declarations(&[DeclarationEdit {
        file: program.file,
        removed: None,
        added: Some((stmt, ast::ScopeKind::Export)),
    }]);

    assert_eq!(refused.err(), Some(DeclarationRefused::NotADeclaration));

    let elsewhere = Span {
        file: program.file,
        start: 1,
        end: 2,
    };
    let refused = program.compiler.ide_edit_declarations(&[DeclarationEdit {
        file: program.file,
        removed: Some(elsewhere),
        added: None,
    }]);

    assert_eq!(refused.err(), Some(DeclarationRefused::NoSuchDeclaration));
}

/// A declaration rewritten in the document is read from the new text, in place of the old, and
/// can be rewritten again.
#[test]
fn a_declaration_rewritten_in_the_text_is_replaced_and_can_be_replaced_again() {
    let mut program = Program::new(PROGRAM);
    let h = program.proc_named("h");
    let old = "f :: (a: s64) -> s64 { return a; }";
    let first = PROGRAM.replace(old, "f :: (a: string) -> s64 { return 1; }");
    let text: Arc<str> = first.as_str().into();
    let at = first.find("f :: ").unwrap();
    let end = at + first[at..].find('\n').unwrap();
    let span = program.declaration_span("f :: ");
    let edited = program
        .compiler
        .ide_replace_declaration(span, &text, at..end)
        .unwrap();

    assert!(edited.bodies.contains(&h), "{:?}", edited.bodies);
    assert!(!edited.errors.is_empty(), "h calls f with a number");

    // Rewritten back, in the segment the first rewrite made.
    let segment = program
        .compiler
        .ide_declaration_containing(
            program
                .compiler
                .src
                .sources
                .len()
                .checked_sub(1)
                .map(|n| FileId(n as u32))
                .unwrap(),
            at as u32 + 1,
            at as u32 + 2,
        )
        .expect("the new declaration is found by its place in the text");
    let text: Arc<str> = PROGRAM.into();
    let at = PROGRAM.find("f :: ").unwrap();
    let end = at + PROGRAM[at..].find('\n').unwrap();
    let edited = program
        .compiler
        .ide_replace_declaration(segment, &text, at..end)
        .unwrap();

    assert!(edited.bodies.contains(&h), "{:?}", edited.bodies);
    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
}
