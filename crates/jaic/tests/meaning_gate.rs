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
