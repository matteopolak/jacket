//! A compile with no meaning rule on records nothing for them.
//! Ours: which facts jaic records when no meaning rule is on
use jaic::meaning::LintSet;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

const PROGRAM: &str = "main :: () { unused := 1; }\n";

fn compile(set: &LintSet) -> Compiler {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    jaic::meaning::enable(&mut compiler, set);
    let _ = compiler.compile_sources(&[ProgramSource::String(PROGRAM.into())]);
    compiler
}

#[test]
fn every_rule_allowed_records_no_use_marks() {
    let set = LintSet::none();
    let compiler = compile(&set);

    assert!(!set.wants_use_marks());
    assert!(!compiler.has_marks(), "no marks were kept");
    assert!(compiler.ed.facts().is_none(), "no facts were recorded");
}

#[test]
fn a_rule_that_is_on_records_use_marks() {
    let set = LintSet::of(&["unused_variable"]);
    let compiler = compile(&set);

    assert!(set.wants_use_marks());
    assert!(compiler.has_marks());
    assert!(
        compiler.ed.facts().is_none(),
        "the editor's record is not turned on"
    );
}

/// The work the marks do follows the program's own declarations. A program that declares
/// nothing but `main` and imports a good part of the standard library keeps no entry for the
/// names and variables the compile met in the library.
#[test]
fn marks_follow_the_programs_own_code_and_not_the_libraries() {
    let stdlib = test_support::repo::stdlib();
    let dir = std::env::temp_dir().join(format!("jaic-meaning-marks-{}", std::process::id()));
    let file = dir.join("main.jai");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &file,
        "#import \"Basic\";\n#import \"Math\";\nmain :: () { print(\"hi %\\n\", sqrt(4.0)); }\n",
    )
    .unwrap();

    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    jaic::meaning::enable(&mut compiler, &LintSet::of(&["unused_variable"]));
    let result = compiler.compile_sources(&[ProgramSource::File(file)]);
    let counts = compiler.marked_counts();

    std::fs::remove_dir_all(&dir).ok();
    result.expect("the program compiles");
    assert_eq!(counts.mentioned, 0, "{counts:?}");
    assert!(
        compiler.marked_files_with_unused().is_empty(),
        "no variable is declared, so no file is read again"
    );
}

/// How many imports of `source` `unused_import` analyses and finds unused.
fn unused_imports_found(name: &str, source: &str) -> usize {
    use jaic::meaning::rules::unused_import::{self, ModuleFacts};

    let stdlib = test_support::repo::stdlib();
    let dir = std::env::temp_dir().join(format!("jaic-meaning-{name}-{}", std::process::id()));
    let file = dir.join("main.jai");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, source).unwrap();

    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    jaic::meaning::enable(&mut compiler, &LintSet::of(&["unused_import"]));
    let result = compiler.compile_sources(&[ProgramSource::File(file)]);

    std::fs::remove_dir_all(&dir).ok();
    result.expect("the program compiles");
    let id = compiler
        .src
        .files
        .iter()
        .map(|f| f.id)
        .find(|&f| compiler.marked_tree(f).is_some())
        .unwrap();
    let ast = compiler.marked_tree(id).unwrap();
    let lexed = compiler.marked_lexed(id).unwrap();

    unused_import::prepare(
        &mut compiler,
        &mut ModuleFacts::default(),
        id,
        &ast,
        (&lexed.tokens, &lexed.comments),
        true,
    )
    .len()
}

/// An unnamed import is not reported where some body went unchecked (here a polymorphic
/// procedure nothing calls), nor in a generated file, so it is not analysed there, unless a
/// suppression's staleness depends on the answer.
#[test]
fn an_import_the_rule_cannot_report_is_not_analysed() {
    let checked = "#import \"Math\";\nmain :: () {}\n";
    let unchecked = "#import \"Math\";\nnever :: (x: $T) {}\nmain :: () {}\n";
    let generated = format!("// Automatically generated.\n{checked}");
    let judged = format!("// jailint: allow-file(unused_import)\n{unchecked}");

    assert_eq!(unused_imports_found("checked", checked), 1);
    assert_eq!(unused_imports_found("unchecked", unchecked), 0);
    assert_eq!(unused_imports_found("generated", &generated), 0);
    assert_eq!(unused_imports_found("judged", &judged), 1);
}

/// Bindings are a library's code, as the standard library is: neither the declarations an
/// installation has nor a build that a project added is read for the rules.
#[test]
fn marks_leave_out_the_modules_of_bindings() {
    let stdlib = test_support::repo::stdlib();
    let dir = std::env::temp_dir().join(format!("jaic-meaning-bindings-{}", std::process::id()));
    let file = dir.join("main.jai");
    let built = dir.join("built");
    let module = built.join("Extensions/Bindings/Added");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("module.jai"), "#import \"Math\";\nTEN :: 10;\n").unwrap();
    std::fs::write(
        &file,
        "#import \"Extensions/Bindings/Added\";\n#import \"Extensions/Bindings/XxHash\";\n\
         main :: () { x := TEN; }\n",
    )
    .unwrap();

    let mut options = Options::host();
    let platform = options.target().bindings_platform().unwrap();

    options.import_paths = vec![
        jaic::project::default_bindings_dir(&stdlib).unwrap(),
        stdlib.clone(),
    ];
    options.bindings.built = vec![(platform.clone(), built)];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, std::sync::Arc::new(NativeFs));

    jaic::meaning::enable(
        &mut compiler,
        &LintSet::of(&["unused_import", "unused_variable"]),
    );
    let result = compiler.compile_sources(&[ProgramSource::File(file)]);
    let kept: Vec<_> = compiler
        .src
        .files
        .iter()
        .filter(|f| compiler.marked_tree(f.id).is_some())
        .map(|f| compiler.src.sources.get(f.id).path.to_string())
        .collect();

    std::fs::remove_dir_all(&dir).ok();
    result.expect("the program compiles");
    assert_eq!(kept.len(), 1, "{kept:?}");
}
