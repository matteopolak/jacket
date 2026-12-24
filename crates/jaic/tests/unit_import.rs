//! A unit imported from its records behaves like the same unit compiled from source
//! (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)):
//! a harness exports the unit in a compile of its own and imports it into a fresh `Compiler`.
//!
//! Ours: Jacket's own tooling and the compiler/library contract
use std::path::Path;
use std::sync::Arc;

use jaic::intern::Sym;
use jaic::sema::scope::{EntityState, Resolved};
use jaic::sema::unit_cache::export_unit;
use jaic::sema::{Compiler, Options, ProgramSource, SharedFs, VirtualFs};

const ENTRY: &str = "/modules/Unit/module.jai";

fn fs() -> SharedFs {
    let mut fs = VirtualFs::default();

    fs.insert(
        ENTRY,
        include_str!("../../../tests/fixtures/unit-cache/import/Unit/module.jai").as_bytes(),
    );
    fs.insert("/modules/Inner/module.jai", "INNER :: 9;\n".as_bytes());
    fs.insert(
        "/app/main.jai",
        include_str!("../../../tests/fixtures/unit-cache/import/main.jai").as_bytes(),
    );
    Arc::new(fs)
}

fn options() -> Options {
    let mut options = Options::host();

    options.preload_stdlib = Some("/modules".into());
    options.runtime_support = false;
    options.runtime_entry_point = false;
    options.runtime_initialization = false;
    options.backtrace_on_crash = false;
    options.import_paths = vec!["/modules".into()];
    options
}

/// The program loaded and its imports settled, from source or with the unit imported first.
fn load(imported: bool) -> Compiler {
    let fs = fs();
    let mut compiler = Compiler::new(options(), fs.clone());

    compiler
        .parse_sources(&[ProgramSource::File("/app/main.jai".into())])
        .expect("loads");

    if imported {
        let records = export_unit(options(), fs, Path::new(ENTRY)).expect("exports");

        compiler
            .import_unit(&records, Path::new(ENTRY))
            .expect("imports");
    }

    compiler.settle_parsed().expect("settles");
    compiler
}

fn unit_scope(compiler: &Compiler) -> jaic::sema::scope::ScopeId {
    let module = compiler
        .ns
        .modules
        .iter()
        .find(|m| m.path.as_deref() == Some(Path::new(ENTRY)))
        .expect("the unit is loaded");

    module.scope
}

/// Every name of the unit with what it resolves to.
fn answers(compiler: &mut Compiler) -> Vec<(String, String)> {
    let scope = unit_scope(compiler);
    let mut out = Vec::new();

    for (id, name) in compiler.declared(scope) {
        let answer = format!("{:?}", compiler.resolve_entity(id));

        out.push((name.as_str().to_owned(), answer));
    }

    out
}

#[test]
fn an_imported_unit_resolves_every_name_as_the_source_does() {
    let mut source = load(false);
    let mut imported = load(true);

    assert_eq!(answers(&mut imported), answers(&mut source));
}

/// Each declaration's place in the unit's source, as a compiler that declared a lot before the
/// unit and one that imported it hold it.
fn orders(compiler: &Compiler) -> Vec<(String, u32)> {
    let scope = unit_scope(compiler);

    compiler
        .declared(scope)
        .into_iter()
        .map(|(id, name)| (name.as_str().to_owned(), compiler.entity(id).order))
        .collect()
}

#[test]
fn a_declaration_has_its_place_in_the_source_however_many_were_made_before() {
    let source = orders(&load(false));
    let imported = orders(&load(true));

    // The first statement is `#scope_export`, so `LIMIT` is the unit's second.
    let first = source.iter().find(|(name, _)| name == "LIMIT").unwrap().1;

    assert_eq!(first, 4, "{source:?}");
    assert_eq!(source, imported);
}

#[test]
fn an_imported_unit_starts_with_its_scalar_constants_resolved() {
    let imported = load(true);
    let scope = unit_scope(&imported);
    let state = |name: &str| {
        let id = imported
            .scope_names(scope, Sym::intern(name))
            .expect("declared")[0];

        imported.entity(id).state.clone()
    };

    for name in ["LIMIT", "GREETING", "ENABLED", "NEGATIVE", "RATIO"] {
        assert!(
            matches!(state(name), EntityState::Done(Resolved::Const { .. })),
            "{name}"
        );
    }

    // Everything else resolves from its syntax when asked.
    for name in ["Color", "add"] {
        assert!(matches!(state(name), EntityState::Unresolved), "{name}");
    }
}

#[test]
fn a_program_using_an_imported_unit_compiles_as_it_does_from_source() {
    let render = |imported: bool| {
        let mut compiler = load(imported);
        let result = compiler.finish_program();

        match result {
            Ok(()) => "ok".to_owned(),
            Err(error) => error.render(&compiler.src.sources),
        }
    };

    assert_eq!(render(true), render(false));
    assert_eq!(render(false), "ok");
}

/// A `using` declaration after the `#if` of the other platform exports on every platform: its range starts at its
/// own `using`, not after the statement before it (which would hold the `#if` the file's parse dropped).
#[test]
fn a_using_declaration_after_a_dropped_platform_branch_exports() {
    for (cpu, other) in [("X64", "ARM64"), ("ARM64", "X64")] {
        let mut fs = VirtualFs::default();
        let source = format!(
            "#if CPU == .{other} {{\n    dropped :: struct {{}}\n}}\n\nusing Kind :: enum u8 {{\n    A :: 1;\n}}\n\n#if CPU == .{cpu} {{\n    kept :: struct {{}}\n}}\n"
        );

        fs.insert(ENTRY, source.as_bytes());

        let records = export_unit(options(), Arc::new(fs), Path::new(ENTRY));

        assert!(records.is_ok(), "{cpu}: {:?}", records.err());
    }
}

/// The names a compile has to know of a `using` enum and a foreign variable come from the
/// record, and reading neither is needed for the program to load.
#[test]
fn a_using_enum_and_a_foreign_variable_load_without_being_read() {
    use jaic::ast::ExprKind;
    use jaic::sema::scope::EntityKind;

    let imported = load(true);
    let scope = unit_scope(&imported);
    let entity = |name: &str| {
        let ids = imported
            .scope_names(scope, Sym::intern(name))
            .unwrap_or_else(|| panic!("`{name}` is declared"));

        assert_eq!(ids.len(), 1, "{name}");
        imported.entity(ids[0])
    };
    let decl = |name: &str| {
        let EntityKind::Decl {
            decl, ..
        } = &entity(name).kind
        else {
            panic!("`{name}` is no declaration")
        };

        decl.clone()
    };

    let shape = decl("Shape");

    assert!(shape.using && shape.value.is_pending(), "Shape was read");

    for member in ["ROUND", "SQUARE"] {
        assert!(matches!(
            decl(member).value.get().map(|v| &v.kind),
            Some(ExprKind::Member(..))
        ));
    }

    for name in ["origin", "corner"] {
        assert!(decl(name).foreign().is_some(), "{name}");
    }

    let records = export_unit(options(), fs(), Path::new(ENTRY)).expect("exports");
    let stubbed: Vec<_> = records.files[0]
        .statements
        .iter()
        .filter_map(|s| s.stub.as_ref())
        .map(|stub| stub.name.name.as_str())
        .collect();

    for name in ["Shape", "origin", "corner"] {
        assert!(stubbed.contains(&name), "{name} is not among {stubbed:?}");
    }
}

/// Two files of a unit may import a module under one name when both name the same module, and
/// the answer is the same whether the unit is read from source or from its records.
#[test]
fn a_named_import_repeated_in_a_unit_is_checked_as_from_source() {
    let compile = |second: &str, imported: bool| {
        let mut fs = VirtualFs::default();

        fs.insert(ENTRY, "#load \"a.jai\";\n#load \"b.jai\";\n".as_bytes());
        fs.insert(
            "/modules/Unit/a.jai",
            "using M :: #import \"Inner\";\nfirst :: M.INNER + INNER;\n".as_bytes(),
        );
        fs.insert(
            "/modules/Unit/b.jai",
            format!("M :: #import \"{second}\";\nsecond :: M.INNER;\n").as_bytes(),
        );
        fs.insert("/modules/Inner/module.jai", "INNER :: 9;\n".as_bytes());
        fs.insert("/modules/Other/module.jai", "INNER :: 1;\n".as_bytes());
        fs.insert(
            "/app/main.jai",
            "#import \"Unit\";\nmain :: () { a := first + second; }\n".as_bytes(),
        );

        let fs: SharedFs = Arc::new(fs);
        let mut compiler = Compiler::new(options(), fs.clone());

        compiler
            .parse_sources(&[ProgramSource::File("/app/main.jai".into())])
            .expect("loads");

        if imported {
            let records = export_unit(options(), fs, Path::new(ENTRY)).map_err(|_| "no records")?;

            compiler
                .import_unit(&records, Path::new(ENTRY))
                .map_err(|_| "no import")?;
        }

        let result = compiler
            .settle_parsed()
            .and_then(|()| compiler.finish_program());

        Ok::<_, &str>(match result {
            Ok(()) => "ok".to_owned(),
            Err(error) => error.message.clone(),
        })
    };

    assert_eq!(compile("Inner", false), Ok("ok".to_owned()));
    assert_eq!(compile("Inner", true), Ok("ok".to_owned()));

    let refused = compile("Other", false).expect("compiles from source");

    assert!(refused.contains("`M`"), "{refused}");
    // A unit that does not compile has no records to read it from.
    assert_ne!(compile("Other", true), Ok("ok".to_owned()));
}
