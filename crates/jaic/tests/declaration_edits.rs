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
                shares_place: false,
                after: None,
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
            shares_place: false,
            after: None,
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
            shares_place: false,
            after: None,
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
        shares_place: false,
        after: None,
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
        shares_place: false,
        after: None,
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

impl Program {
    /// Rewrites the declaration that begins with `start` (one line) as `new`, reading the
    /// whole text `text` as the document, as the editor does.
    fn rewrite(
        &mut self,
        text: &str,
        start: &str,
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        self.rewrite_as(text, start, start)
    }

    /// `rewrite` where the new line begins with `now`, not with the old line's `start`.
    fn rewrite_as(
        &mut self,
        text: &str,
        start: &str,
        now: &str,
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        let span = self.declaration_span(start);
        let at = text.find(now).unwrap();
        let end = at + text[at..].find('\n').unwrap();
        let text: Arc<str> = text.into();

        self.compiler.ide_replace_declaration(span, &text, at..end)
    }
}

const TYPES: &str = "\
Point :: struct { x: s64; y: s64; }
length :: (p: Point) -> s64 { return p.x + p.y; }
main :: () { p: Point; p.x = 1; length(p); }
";

/// A struct that gains a member is made again, and what was made from it with it: the procedure
/// that takes it and the body that uses both.
#[test]
fn a_struct_that_gains_a_member_is_replaced_with_what_was_made_from_it() {
    let mut program = Program::new(TYPES);
    let text = TYPES.replace("y: s64; }", "y: s64; z: s64; }");
    let edited = program.rewrite(&text, "Point :: ").unwrap();

    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
    assert!(!edited.bodies.is_empty(), "the bodies that used the struct");

    // A member the procedure reads is gone: its body is checked against the new struct.
    let text = TYPES.replace("y: s64; }", "z: s64; }");
    let mut program = Program::new(TYPES);
    let edited = program.rewrite(&text, "Point :: ").unwrap();

    assert!(
        edited.errors.iter().any(|e| e.message.contains('y')),
        "{:?}",
        edited.errors
    );
}

const ENUMS: &str = "\
Color :: enum { RED; GREEN; }
code :: (c: Color) -> s64 { if c == .RED return 1; return 2; }
main :: () { code(.GREEN); }
";

#[test]
fn an_enum_that_loses_a_member_checks_what_used_it() {
    let mut program = Program::new(ENUMS);
    let text = ENUMS.replace("RED; GREEN;", "RED; GREEN; BLUE;");
    let edited = program.rewrite(&text, "Color :: ").unwrap();

    assert!(edited.errors.is_empty(), "{:?}", edited.errors);

    let mut program = Program::new(ENUMS);
    let text = ENUMS.replace("RED; GREEN;", "GREEN;");
    let edited = program.rewrite(&text, "Color :: ").unwrap();

    assert!(
        edited.errors.iter().any(|e| e.message.contains("RED")),
        "{:?}",
        edited.errors
    );
}

const POLY: &str = "\
twice :: (x: $T) -> T { return x + x; }
main :: () { a := twice(2); b := twice(1.5); }
";

#[test]
fn a_polymorphic_procedure_that_changes_makes_its_instances_again() {
    let mut program = Program::new(POLY);
    let main = program.proc_named("main");
    let text = POLY.replace("x + x", "x * x");
    let edited = program.rewrite(&text, "twice :: ").unwrap();

    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
    assert!(edited.bodies.contains(&main), "{:?}", edited.bodies);

    // The instances are checked against the new body: a string cannot be multiplied.
    let mut program = Program::new(
        "twice :: (x: $T) -> T { return x + x; }\nmain :: () { a := twice(\"s\"); }\n",
    );
    let text = "twice :: (x: $T) -> T { return x * x; }\nmain :: () { a := twice(\"s\"); }\n";
    let edited = program.rewrite(text, "twice :: ").unwrap();

    assert!(!edited.errors.is_empty(), "{:?}", edited.errors);
}

const KEPT: &str = "\
LIMIT :: 8;
clamp :: (n: s64) -> s64 { if n > LIMIT return LIMIT; return n; }
main :: () { clamp(9); }
";

/// A declaration pasted after another is what is replaced, written as the whole block the edit
/// touched: the one before it, which did not change, stays as it is, and so does what was checked
/// against it.
#[test]
fn a_declaration_pasted_after_another_leaves_it_and_its_users_alone() {
    let mut program = Program::new(KEPT);
    let kept = program.declaration_span("clamp :: ");
    let pasted = "twice :: (n: s64) -> s64 { return n * 2; }\n";
    let main_at = KEPT.find("main :: ").unwrap();
    let text: Arc<str> = format!("{}{pasted}{}", &KEPT[..main_at], &KEPT[main_at..]).into();
    let at = KEPT.find("clamp :: ").unwrap();
    let block = Span {
        end: kept.end + 1,
        ..kept
    };
    let edited = program
        .compiler
        .ide_replace_declarations(&[kept], block, &text, at..main_at + pasted.len())
        .unwrap();

    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
    assert_eq!(edited.redeclared, 0);
    assert!(edited.bodies.is_empty(), "{:?}", edited.bodies);

    // The block it took starts where `clamp` ends.
    let (placed, range) = edited.placed.unwrap();

    assert_eq!(placed.start, kept.end);
    assert_eq!(range.start, at + KEPT[at..].find('\n').unwrap());
    program.proc_named("twice");
}

/// A declaration taken out of the text is taken out of the compile when nothing uses it; one a
/// body uses is refused, and the compile is not kept.
#[test]
fn a_declaration_taken_out_is_dropped_and_what_uses_it_is_checked_again() {
    let source = "\
used :: () -> s64 { return 1; }
alone :: () -> s64 { return 2; }
main :: () { used(); }
";
    let mut program = Program::new(source);
    let alone = program.declaration_span("alone :: ");
    let text: Arc<str> = source
        .replace("alone :: () -> s64 { return 2; }\n", "")
        .into();
    let main_at = text.find("main :: ").unwrap();
    let block = Span {
        end: alone.end + 1,
        ..alone
    };
    let edited = program
        .compiler
        .ide_replace_declarations(&[alone], block, &text, alone.start as usize..main_at)
        .unwrap();

    assert!(edited.bodies.is_empty(), "{:?}", edited.bodies);

    let used = program.declaration_span("used :: ");
    let text: Arc<str> = source
        .replace("used :: () -> s64 { return 1; }\n", "")
        .into();
    let removed = program
        .compiler
        .ide_replace_declarations(
            &[used],
            Span {
                end: used.end + 1,
                ..used
            },
            &text,
            used.start as usize..used.start as usize,
        )
        .unwrap();

    assert_eq!(removed.bodies.len(), 1, "main is checked again");
    assert!(
        removed.errors.iter().any(|e| e.message.contains("used")),
        "{:?}",
        removed.errors
    );
}

const SKETCHED: &str = "\
first :: () -> s64 { return 1; }
identity :: (x: $T, y: $U) -> T { return x; }
main :: () { first(); }
";

/// What the sketches recorded stays what the marks of the record say after a declaration in
/// front of them is replaced: every one of those references lies in the polymorphic procedure.
#[test]
fn the_references_of_a_sketch_stay_marked_when_a_declaration_before_them_is_replaced() {
    let mut program = Program::new(SKETCHED);

    program.compiler.ide_sketch_polymorphs();

    let first = program.declaration_span("first :: ");
    let identity = program.declaration_span("identity :: ");
    let text: Arc<str> = SKETCHED.replace("return 1;", "return 2;").into();
    let main_at = text.find("identity :: ").unwrap();

    program
        .compiler
        .ide_replace_declarations(&[first], first, &text, 0..main_at - 1)
        .unwrap();

    let facts = program.compiler.ed.facts().unwrap();
    let run = facts.sketch_runs.first().unwrap();
    let (from, to) = (run.from.refs, run.to.unwrap().refs);

    assert!(from < to, "the sketch recorded nothing");

    for r in &facts.refs[from..to] {
        assert!(
            r.span.file == identity.file
                && identity.start <= r.span.start
                && r.span.end <= identity.end,
            "{:?} lies outside the sketched procedure",
            r.span
        );
    }
}

#[test]
fn checking_a_body_again_does_not_grow_the_log_of_outer_names() {
    let mut program = Program::new(
        "K :: 7;\nhelper :: () {}\nmain :: () { x := K; helper(); local :: () -> s64 { return K; } }\n\
         edited :: () { y := K; helper(); }\n",
    );
    let after_compile = program.compiler.outer_uses_logged();
    let id = program.proc_named("edited");

    for version in 0..30 {
        let body = program.compiler.proc(id).lit.body_span().unwrap();
        let text = program.compiler.src.sources.get(body.file).text.clone();
        let edited: Arc<str> = format!(
            "{}{{ y := K + {version}; helper(); }}{}",
            &text[..body.start as usize],
            &text[body.end as usize..]
        )
        .into();
        let start = body.start as usize;
        let end = start + edited[start..].find('}').unwrap() + 1;
        let replaced = program
            .compiler
            .ide_replace_body(id, &edited, start..end)
            .unwrap();

        assert!(replaced.errors.is_empty(), "{:?}", replaced.errors);
        assert_eq!(
            program.compiler.outer_uses_logged(),
            after_compile,
            "edit {version}"
        );
    }
}

const POLYMORPHIC: &str = "\
Count :: 4;
Box :: struct (T: Type) { data: [Count] T; }
main :: () { b: Box(int); b.data[0] = 1; }
";

/// An edit refused once the compile has changed says so, so the caller drops the compile. Two
/// procedures that cannot be told apart are found only after the new one is declared.
#[test]
fn a_refusal_after_the_edit_was_made_says_the_compile_changed() {
    let mut program = Program::new(PROGRAM);
    let text = PROGRAM.replace(
        "g :: () -> s64 { return 1; }",
        "f :: (b: s64) -> s64 { return 1; }",
    );
    let refused = program.rewrite_as(&text, "g :: ", "f :: (b").err().unwrap();

    assert!(program.compiler.ide_half_edited(), "{refused:?}");
}

/// A polymorphic struct that comes or goes is refused before the compile takes the new text in.
#[test]
fn replacing_a_polymorphic_struct_takes_nothing_in() {
    let mut program = Program::new(POLYMORPHIC);
    let text = POLYMORPHIC.replace("data: [Count] T;", "data: [Count] T; n: int;");
    let sources = program.compiler.src.sources.len();
    let refused = program.rewrite(&text, "Box :: ").err().unwrap();

    assert_eq!(refused, DeclarationRefused::Type);
    assert!(!program.compiler.ide_half_edited());
    assert_eq!(program.compiler.src.sources.len(), sources);
}

const CLASH: &str = "\
twice :: (a: s64) {}
twice :: (a: s64) {}
g :: () -> s64 { return 1; }
main :: () { g(); }
lonely :: () { x: s64 = \"text\"; }
";

/// Two procedures a check cannot tell apart are reported once, and an edit that touches neither
/// is taken in all the same: the check went on past them.
#[test]
fn an_edit_away_from_clashing_procedures_is_taken_in() {
    let mut program = Program::new(CLASH);
    let edited = program.add("unrelated :: () {}\n", "unrelated :: ");

    assert!(edited.bodies.is_empty(), "{:?}", edited.bodies);
    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
}

/// An edit of the clashing name itself is for a check of the whole program.
#[test]
fn an_edit_of_a_clashing_name_is_refused() {
    let mut program = Program::new(CLASH);
    let stmt = program.statement("twice :: (a: float) {}", "twice :: ");
    let refused = program.compiler.ide_edit_declarations(&[DeclarationEdit {
        file: program.file,
        removed: None,
        added: Some((stmt, ast::ScopeKind::Export)),
        shares_place: false,
        after: None,
    }]);

    assert_eq!(refused.err(), Some(DeclarationRefused::Duplicate));
}
