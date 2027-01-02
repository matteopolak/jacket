//! The compiler reusing and retrying a failed import discovery.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use jaic::ide::IdeFacts;
use jaic::sema::{Compiler, Options};

use crate::import_discovery::CountingFs;

fn compiler(source: &str) -> (Compiler, Arc<CountingFs>, jaic::sema::ScopeId, usize) {
    let fs = Arc::new(CountingFs::default());

    fs.insert("/discovery/main.jai", source);
    fs.insert(
        "/discovery/modules/Available/module.jai",
        "published :: 42;",
    );
    fs.insert(
        "/discovery/modules/Configured/module.jai",
        "#module_parameters(ENABLED: bool); published :: ENABLED;",
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.stack_trace = false;
    options.import_paths = vec!["/discovery/modules".into()];
    let mut c = Compiler::new(options, fs.clone());

    assert!(c.compile_program(Path::new("/discovery/main.jai")).is_err());
    let (scope, index) =
        c.ns.scopes
            .iter()
            .enumerate()
            .find_map(|(s, scope)| {
                scope.imports.iter().enumerate().find_map(|(i, entry)| {
                    matches!(&entry.import.source, jaic::ast::ImportSource::Module(name)
                if &**name == "Unavailable" || &**name == "Configured")
                    .then_some((jaic::sema::ScopeId(s as u32), i))
                })
            })
            .unwrap();

    c.ed.record(IdeFacts::new(vec![jaic::ide::IdeRoot::under(
        "/discovery/",
    )]));
    fs.listings.store(0, Relaxed);
    (c, fs, scope, index)
}

const SOURCE: &str = "#import \"Unavailable\"; #import \"Available\"; healthy :: () -> s64 { return published; } independent :: () { independent_missing; } trigger :: () -> s64 { return 7; } main :: () {}";

#[test]
fn unchanged_missing_import_reuses_discovery_and_keeps_real_errors() {
    let (mut c, fs, scope, index) = compiler(SOURCE);
    let first = c.import_module(scope, index).unwrap_err();
    let first_detail = format!("{first:?}");
    let listings = fs.listings.load(Relaxed);

    assert!(
        listings > 0,
        "first discovery must really inspect the filesystem"
    );

    for _ in 0..32 {
        let error = c.import_module(scope, index).unwrap_err();

        assert_eq!(
            format!("{error:?}"),
            first_detail,
            "preserve spans, notes, fixes and help"
        );
    }

    assert_eq!(
        fs.listings.load(Relaxed),
        listings,
        "unchanged failed import must not repeat filesystem discovery"
    );
    let errors = c.ide_check_all();

    assert!(
        errors.iter().any(|e| e.message.contains("Unavailable")),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("independent_missing")),
        "{errors:?}"
    );
    let healthy = c
        .out
        .program
        .func_names
        .iter()
        .position(|n| n == "healthy")
        .unwrap();

    assert!(
        c.out.program.funcs[healthy].is_some(),
        "resolved imported declarations remain checked"
    );
}

#[test]
fn changed_import_directories_retry_real_discovery() {
    let (mut c, fs, scope, index) = compiler(SOURCE);

    assert!(c.import_module(scope, index).is_err());
    fs.insert("/alternate/Unavailable/module.jai", "new_binding :: 19;");
    c.options.import_paths.push(PathBuf::from("/alternate"));
    let module = c.import_module(scope, index).unwrap().unwrap();

    assert_eq!(c.ns.modules[module.0 as usize].files.len(), 1);
}

#[test]
fn actual_compile_time_execution_invalidates_missing_discovery() {
    let (mut c, fs, scope, index) = compiler(SOURCE);

    assert!(c.import_module(scope, index).is_err());
    fs.insert(
        "/discovery/modules/Unavailable/module.jai",
        "new_binding :: 19;",
    );
    let text = "value :: #run trigger();";
    let file = c
        .src
        .sources
        .add("/discovery/execution-probe.jai", text.into());
    let parsed = jaic::parser::parse_file(file, text).unwrap();
    let jaic::ast::StmtKind::Decl(decl) = &parsed.stmts[0].kind else {
        panic!("declaration");
    };
    let value = c
        .eval_const(scope, decl.value.get().unwrap(), None)
        .unwrap();

    assert!(matches!(
        value.const_value(),
        Some(jaic::sema::value::Value::Int(7))
    ));
    assert!(
        c.import_module(scope, index).unwrap().is_some(),
        "actual execution must permit filesystem changes"
    );
}

#[test]
fn argument_binding_progress_is_resolved_before_missing_discovery_reuse() {
    let (mut c, _, scope, index) =
        compiler("#import \"Configured\"(ENABLED = setting); main :: () {}");

    assert!(
        c.import_module(scope, index)
            .unwrap_err()
            .message
            .contains("setting")
    );
    c.add_source(&jaic::sema::ProgramSource::String(
        "setting :: true;".into(),
    ))
    .unwrap();
    assert!(c.import_module(scope, index).unwrap().is_some());
}

#[test]
fn strict_resolution_does_not_reuse_editor_discovery_memo() {
    let (mut c, fs, scope, index) = compiler(SOURCE);

    assert!(c.import_module(scope, index).is_err());
    c.ed.stop();
    let before = fs.listings.load(Relaxed);

    assert!(c.import_module(scope, index).is_err());
    let after = fs.listings.load(Relaxed);

    assert!(after > before);
    assert!(c.import_module(scope, index).is_err());
    assert!(fs.listings.load(Relaxed) > after);
}
