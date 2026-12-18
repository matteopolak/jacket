//! Regressions for module resolution and distribution policy.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};
#[cfg(unix)]
use test_support::TempDir;

fn compiler(files: &[(&str, &str)], bootstrap: bool) -> Compiler {
    let mut fs = VirtualFs::default();

    for &(path, source) in files {
        fs.insert(path, source.as_bytes());
    }

    let mut options = Options::host();

    options.runtime_support = false;
    options.import_paths = vec!["/lib".into()];

    if bootstrap {
        options.preload = Some("/lib/prelude/module.jai".into());
    }

    Compiler::new(options, Arc::new(fs))
}

fn succeeds(c: &mut Compiler) {
    if let Err(error) = c.compile_program(Path::new("/app/main.jai")) {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn forward_overlay_field_types_keep_the_loaded_declaration_file_scope() {
    let files = [
        (
            "/lib/Views/module.jai",
            "#load \"record.jai\"; #load \"private.jai\";",
        ),
        (
            "/lib/Views/record.jai",
            "#scope_file Local :: u64; #scope_export Record :: struct { #overlay(anchor) alias:type_of(anchor); anchor:Local; }",
        ),
        ("/lib/Views/private.jai", "#scope_file Local :: u8;"),
        (
            "/app/main.jai",
            "V :: #import \"Views\"; #assert size_of(V.Record)==8; #assert offset_of(V.Record,\"alias\")==0; main :: () {}",
        ),
    ];
    let mut c = compiler(&files, false);

    succeeds(&mut c);
    let mut invalid = files;

    invalid[3].1 = "V :: #import \"Views\"; bad:V.Local; main :: () {}";
    let mut c = compiler(&invalid, false);

    rejects(&mut c, "Local");
}

#[test]
fn an_import_inside_a_body_is_found_next_to_the_file_that_writes_it() {
    // The scope of a procedure body names no file of its own; the import's folder comes from
    // the file around it, not from the first file the compiler loaded.
    let files = [
        (
            "/lib/Views/module.jai",
            "f :: () -> int { O :: #import,file \"other.jai\"; return O.g(); }",
        ),
        ("/lib/Views/other.jai", "g :: () -> int { return 7; }"),
        (
            "/app/main.jai",
            "V :: #import \"Views\"; main :: () { x := V.f(); }",
        ),
    ];
    let mut c = compiler(&files, false);

    succeeds(&mut c);
}

fn rejects(c: &mut Compiler, name: &str) {
    let error = c
        .compile_program(Path::new("/app/main.jai"))
        .expect_err("source violating visibility must be rejected");

    assert!(
        error.message.contains(name),
        "{}",
        error.render(&c.src.sources)
    );
}

#[test]
fn qualified_constant_aggregate_members_are_not_writable_places() {
    for target in [
        "M.values[0]",
        "M.record.value",
        "M.records[0].value",
        "M.Alias.values[0]",
    ] {
        let source = format!("M :: #import \"Data\"; main :: () {{ {target} = 9; }}");
        let mut c = compiler(
            &[
                (
                    "/lib/Data/module.jai",
                    "R :: struct { value:int; } values :: int.[1,2]; record :: R.{3}; records :: R.[R.{4}]; Alias :: #import \"Data\";",
                ),
                ("/app/main.jai", &source),
            ],
            false,
        );

        rejects(&mut c, "constant");
    }

    let mut c = compiler(
        &[
            (
                "/lib/Data/module.jai",
                "R :: struct { value:int; } record :: R.{3};",
            ),
            (
                "/app/main.jai",
                "M :: #import \"Data\"; pair :: () -> (bool,int) { return true,9; } main :: () { ok:, M.record.value = pair(); }",
            ),
        ],
        false,
    );

    rejects(&mut c, "constant");
}

#[test]
fn aggregate_assignment_validation_keeps_macro_caller_scope() {
    let mut c = compiler(
        &[(
            "/app/main.jai",
            "R :: struct { value:int; } write :: () #expand { `value.value = 9; } check :: () -> int { value:R; write(); return value.value; } #assert(check()==9); main :: () {}",
        )],
        false,
    );

    succeeds(&mut c);
}

#[test]
fn implicit_runtime_load_passes_only_reviewed_module_parameters() {
    let mut fs = VirtualFs::default();

    fs.insert("/lib/Runtime_Support/module.jai",r"
        #module_parameters(DEFINE_SYSTEM_ENTRY_POINT:bool, DEFINE_INITIALIZATION:bool, ENABLE_BACKTRACE_ON_CRASH:bool);
        #assert(DEFINE_SYSTEM_ENTRY_POINT);
        #assert(!DEFINE_INITIALIZATION);
        #assert(ENABLE_BACKTRACE_ON_CRASH);
    ".as_bytes());
    let mut options = Options::host();

    options.runtime_support = true;
    options.runtime_entry_point = true;
    options.runtime_initialization = false;
    options.backtrace_on_crash = true;
    options.import_paths = vec!["/lib".into()];
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(error) = c.load_bootstrap() {
        panic!("{}", error.render(&c.src.sources));
    }
}

#[test]
fn nondefault_runtime_storage_cannot_be_silently_ignored() {
    let mut options = Options::host();

    options.temporary_storage_size = 65536;
    options.import_paths = vec!["/lib".into()];
    let mut fs = VirtualFs::default();

    fs.insert("/lib/Runtime_Support/module.jai", "#module_parameters(DEFINE_SYSTEM_ENTRY_POINT:bool, DEFINE_INITIALIZATION:bool, ENABLE_BACKTRACE_ON_CRASH:bool);".as_bytes());
    fs.insert("/app/main.jai", "main :: () {}".as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));
    let error = c
        .compile_program(Path::new("/app/main.jai"))
        .expect_err("missing runtime configuration must diagnose");

    assert!(error.message.contains("temporary_storage_size"));
}

#[test]
fn library_modules_do_not_ignore_unknown_excess_or_duplicate_arguments() {
    for (module, args) in [
        (
            "#module_parameters(N:int=0); touch::()->int{return N;}",
            "UNKNOWN=1",
        ),
        (
            "#module_parameters(N:int=0); touch::()->int{return N;}",
            "1,2",
        ),
        (
            "#module_parameters(N:int=0); touch::()->int{return N;}",
            "1,N=2",
        ),
        ("touch::()->int{return 0;}", "UNKNOWN=1"),
        ("#if true { touch::()->int{return 0;} }", "UNKNOWN=1"),
        ("#module_parameters(N:int); touch::()->int{return 7;}", ""),
    ] {
        let source = format!("M::#import \"Contract\"({args}); main::(){{ n:=M.touch(); }}");
        let mut c = compiler(
            &[
                ("/lib/prelude/module.jai", ""),
                ("/lib/Contract/module.jai", module),
                ("/app/main.jai", &source),
            ],
            true,
        );
        let error = c
            .compile_program(Path::new("/app/main.jai"))
            .expect_err("library imports obey ordinary module binding rules");

        assert!(
            error.message.contains("parameter") || error.message.contains("argument"),
            "{}",
            error.render(&c.src.sources)
        );
    }
}

#[test]
fn loaded_constructor_and_generic_factory_keep_the_declaring_type_namespace() {
    let mut c = compiler(
        &[
            (
                "/lib/Record/module.jai",
                "#load \"types.jai\"; #load \"constructor.jai\"; Alias :: Buffer;",
            ),
            (
                "/lib/Record/types.jai",
                "Buffer :: struct { value:int=seed; next:*Buffer; } #scope_file seed :: 37;",
            ),
            (
                "/lib/Record/constructor.jai",
                "create :: () -> Buffer { return F.build(Buffer); } #scope_file F :: #import \"Factory\";",
            ),
            (
                "/lib/Factory/module.jai",
                "Buffer :: struct { other:u8=99; } build :: ($T:Type) -> T { return T.{}; }",
            ),
            (
                "/app/main.jai",
                "R :: #import \"Record\"; F :: #import \"Factory\"; #assert(R.Buffer==R.Alias); #assert(R.Buffer!=F.Buffer); #assert(type_of(R.create())==R.Buffer); #assert(R.create().value==37); main :: () {}",
            ),
        ],
        false,
    );

    succeeds(&mut c);
}

#[test]
fn loaded_module_parameters_resolve_private_file_types_and_interfaces() {
    for (declaration, args, assertion) in [
        (
            "#module_parameters(N: C.Count = 7); #scope_export touch :: () -> C.Count { return N; }",
            "",
            "#assert(M.touch()==7); #assert(type_of(M.N)==D.Count);",
        ),
        (
            "#module_parameters(N: C.Count = 7); #scope_export touch :: () -> C.Count { return N; }",
            "N=8",
            "#assert(M.touch()==8); #assert(type_of(M.N)==D.Count);",
        ),
        (
            "#module_parameters(HOOKS: $I/interface C.Required = C.Required); #scope_export touch :: () -> int { return 7; }",
            "",
            "#assert(M.HOOKS==D.Required);",
        ),
        (
            "#module_parameters(HOOKS: $I/interface C.Required = C.Required); #scope_export touch :: () -> int { return 7; }",
            "HOOKS=Good",
            "#assert(M.HOOKS==Good);",
        ),
    ] {
        let header = format!("#scope_file C :: #import \"Contract\"; {declaration}");
        let source = format!(
            "D :: #import \"Contract\"; Good :: struct {{ run :: inline (value:int) {{}} }} M :: #import \"Record\"({args}); {assertion} main :: () {{}}"
        );
        let mut c = compiler(
            &[
                (
                    "/lib/Contract/module.jai",
                    "Count :: #type,distinct s32; Required :: struct { run :: inline (value:int) {} }",
                ),
                ("/lib/Record/module.jai", "#load \"parameters.jai\";"),
                ("/lib/Record/parameters.jai", &header),
                ("/app/main.jai", &source),
            ],
            false,
        );

        succeeds(&mut c);
    }

    let mut c = compiler(
        &[
            (
                "/lib/Contract/module.jai",
                "Required :: struct { run :: inline (value:int) {} }",
            ),
            ("/lib/Record/module.jai", "#load \"parameters.jai\";"),
            (
                "/lib/Record/parameters.jai",
                "#scope_file C :: #import \"Contract\"; #module_parameters(HOOKS: $I/interface C.Required); #scope_export touch :: () -> int { return 7; }",
            ),
            (
                "/app/main.jai",
                "Broken :: struct {} M :: #import \"Record\"(HOOKS=Broken); main :: () {}",
            ),
        ],
        false,
    );

    rejects(&mut c, "run");
}

#[test]
fn unused_program_parameters_can_bind_after_the_initial_import() {
    let mut c = compiler(
        &[
            ("/lib/Record/module.jai", "#module_parameters()(N:int);"),
            (
                "/app/main.jai",
                "A :: #import \"Record\"; B :: #import \"Record\"()(N=9); #assert(A.N==9); #assert(B.N==9); main :: () {}",
            ),
        ],
        false,
    );

    succeeds(&mut c);
}

#[test]
fn module_arguments_retain_literal_precision_and_use_real_conversion() {
    let mut c = compiler(
        &[
            ("/lib/typed/module.jai", "#module_parameters(P: float32);"),
            ("/app/main.jai", "M :: #import \"typed\"(0.123456789);"),
        ],
        false,
    );

    rejects(&mut c, "requires float64");
    let mut c = compiler(
        &[
            (
                "/lib/untyped/module.jai",
                "#module_parameters(P := 0.0); value :: P;",
            ),
            (
                "/app/main.jai",
                "M :: #import \"untyped\"(0.12345678); #assert(type_of(M.value) == float64);",
            ),
        ],
        false,
    );

    succeeds(&mut c);
}

#[test]
fn editor_completions_apply_import_and_transitive_reexport_filters() {
    use jaic::ide::IdeReceiver;
    use jaic::sema::scope::ScopeId;
    use jaic::sema::value::ModuleId;
    let mut c = compiler(
        &[
            (
                "/lib/Impl/module.jai",
                "shown :: 7; hidden :: 9; extra :: 11;",
            ),
            (
                "/lib/Inner/module.jai",
                "using,except(hidden) I :: #import \"Impl\";",
            ),
            (
                "/lib/Facade/module.jai",
                "using,only(shown) I :: #import \"Inner\";",
            ),
            (
                "/app/main.jai",
                "using,only(shown) I :: #import \"Impl\"; F :: #import \"Facade\"; #assert(shown == F.shown);",
            ),
        ],
        false,
    );

    succeeds(&mut c);
    let facade =
        c.ns.modules
            .iter()
            .position(|m| m.path.as_deref() == Some(Path::new("/lib/Facade/module.jai")))
            .unwrap();
    let exported = c.ide_members(IdeReceiver::Module(ModuleId(facade as u32)));

    assert!(exported.iter().any(|n| n.name == "shown"));
    assert!(
        !exported
            .iter()
            .any(|n| n.name == "hidden" || n.name == "extra")
    );
    let file = (0..c.src.sources.len())
        .map(|i| jaic::source::FileId(i as u32))
        .find(|&f| {
            c.src.sources.get(f).path.as_file() == Some(std::path::Path::new("/app/main.jai"))
        })
        .unwrap();
    let scope =
        c.ns.scopes
            .iter()
            .position(|s| s.file == Some(file))
            .unwrap();
    let visible = c.ide_visible(ScopeId(scope as u32), file, u32::MAX);

    assert!(visible.iter().any(|n| n.name == "shown"));
    assert!(
        !visible
            .iter()
            .any(|n| n.name == "hidden" || n.name == "extra"),
        "{visible:?}"
    );
}

#[test]
fn procedure_and_macro_using_parameters_retain_member_filters() {
    for qualifier in ["", "#expand"] {
        for filter in ["only(x)", "only(.[\"x\"])", "except(y)", "except(.[\"y\"])"] {
            let source = format!(
                "Point :: struct {{ x: int; y: int; }} update :: (using,{filter} p: *Point) {qualifier} {{ x = 7; y = 9; }} main :: () {{ p: Point; update(*p); }}"
            );
            let mut c = compiler(&[("/app/main.jai", &source)], false);

            rejects(&mut c, "y");
        }
    }

    for qualifier in ["", "#expand"] {
        for filter in ["map(renamed=x)", "map(rename)"] {
            let source = format!(
                "rename :: (names: [] string) {{ for *names if it.* == \"x\" it.* = \"renamed\"; }} Point :: struct {{ x: int; y: int; }} update :: (using,{filter} p: *Point) {qualifier} {{ renamed = 7; }} check :: () -> int {{ p: Point; update(*p); return p.x; }} #assert(check() == 7);"
            );
            let mut c = compiler(&[("/app/main.jai", &source)], false);

            succeeds(&mut c);
        }
    }
}

#[test]
fn embedded_computed_filters_keep_original_member_storage() {
    let shared = "Point :: struct { x: int; y: int; } Container :: struct { using,only(.[\"x\"]) point: Point; } object: Container; #assert(*object.x == *object.point.x);";
    let mut c = compiler(&[("/app/main.jai", shared)], false);

    succeeds(&mut c);
    let negative = format!("{shared} #assert(object.y == 0);");
    let mut c = compiler(&[("/app/main.jai", &negative)], false);

    rejects(&mut c, "y");
    let mapped = "rename :: (names: [] string) { for *names if it.* == \"x\" it.* = \"axis\"; } Point :: struct { x: int; y: int; } Container :: struct { using,map(rename) point: Point; } object: Container; #assert(*object.axis == *object.point.x);";
    let mut c = compiler(&[("/app/main.jai", mapped)], false);

    succeeds(&mut c);
}

#[test]
fn bootstrap_alias_preserves_types_and_storage() {
    let mut c = compiler(
        &[
            (
                "/lib/prelude/module.jai",
                "Record :: struct { n: int; } state: int;",
            ),
            (
                "/app/main.jai",
                "P :: #import \"Preload\"; #assert(P.Record == Record); #assert(*P.state == *state);",
            ),
        ],
        true,
    );

    succeeds(&mut c);
    assert_eq!(
        c.ns.modules
            .iter()
            .filter(|m| m.path.as_deref() == Some(Path::new("/lib/prelude/module.jai")))
            .count(),
        1
    );
}

#[test]
fn selected_bootstrap_cannot_be_shadowed_by_local_preload() {
    let mut c = compiler(
        &[
            ("/lib/prelude/module.jai", "Record :: struct { n: int; }"),
            (
                "/app/modules/Preload/module.jai",
                "Record :: struct { n: int; }",
            ),
            (
                "/app/main.jai",
                "P :: #import \"Preload\"; #assert(P.Record == Record);",
            ),
        ],
        true,
    );

    succeeds(&mut c);
}

#[test]
fn bootstrap_discovery_uses_only_canonical_entry() {
    let mut fs = VirtualFs::default();

    fs.insert("/lib/module.jai", b"legacy".as_slice());
    assert_eq!(jaic::find_preload(&fs, Path::new("/lib")), None);
    fs.insert("/lib/prelude/module.jai", b"".as_slice());
    assert_eq!(
        jaic::find_preload(&fs, Path::new("/lib")),
        Some("/lib/prelude/module.jai".into())
    );
    assert_eq!(
        jaic::stdlib_root_from_preload(Path::new("/lib/prelude/module.jai")),
        Some(Path::new("/lib"))
    );
}

#[test]
fn module_scope_declarations_are_qualified_members() {
    let mut c = compiler(
        &[
            (
                "/lib/M/module.jai",
                "#scope_module hidden :: 11; #scope_export visible :: hidden + 2;",
            ),
            (
                "/app/main.jai",
                "M :: #import \"M\"; #assert(M.visible == 13); #assert(M.hidden == 11);",
            ),
        ],
        false,
    );

    succeeds(&mut c);
}

#[test]
fn named_private_imports_in_loaded_files_do_not_leak() {
    let mut c = compiler(
        &[
            ("/lib/Private/module.jai", "secret :: 17;"),
            (
                "/app/piece.jai",
                "#scope_file P :: #import \"Private\"; #assert(P.secret == 17);",
            ),
            (
                "/app/main.jai",
                "#load \"piece.jai\"; #assert(secret == 17);",
            ),
        ],
        false,
    );

    rejects(&mut c, "secret");
}

#[test]
fn only_import_does_not_offer_filtered_out_names_as_fallback() {
    let mut c = compiler(
        &[
            ("/lib/M/module.jai", "shown :: 7; hidden :: 9;"),
            (
                "/app/main.jai",
                "using,only(shown) M :: #import \"M\"; #assert(shown == 7); #assert(M.hidden == 9); #assert(hidden == 9);",
            ),
        ],
        false,
    );

    rejects(&mut c, "hidden");
}

#[test]
fn loaded_file_has_independent_visibility_and_private_shadowing() {
    let mut c = compiler(
        &[
            (
                "/app/piece.jai",
                "shared :: 5; #scope_file shadow :: 19; #assert(shadow == 19); #assert(local == 23); #scope_module local :: 23;",
            ),
            (
                "/app/main.jai",
                "shadow :: 13; #scope_file #load \"piece.jai\"; #assert(shared == 5); #assert(shadow == 13); #assert(local == 23);",
            ),
        ],
        false,
    );

    succeeds(&mut c);
}

#[test]
fn imported_module_cannot_look_into_importer_scope() {
    let mut c = compiler(
        &[
            ("/lib/M/module.jai", "value :: application_only;"),
            (
                "/app/main.jai",
                "application_only :: 41; M :: #import \"M\"; #assert(M.value == 41);",
            ),
        ],
        false,
    );

    rejects(&mut c, "application_only");
}

#[test]
fn applications_cannot_import_or_load_library_internals() {
    for source in [
        "#import \"internal/Hidden\"; #assert(secret == 31);",
        "H :: #import,file \"../lib/internal/Hidden/module.jai\"; #assert(H.secret == 31);",
        "H :: #import,dir \"../lib/internal/Hidden\"; #assert(H.secret == 31);",
        "#load \"../lib/internal/Hidden/module.jai\"; #assert(secret == 31);",
        "#load \"../lib/Public/../internal/Hidden/module.jai\"; #assert(secret == 31);",
    ] {
        let mut c = compiler(
            &[
                ("/lib/prelude/module.jai", ""),
                ("/lib/internal/Hidden/module.jai", "secret :: 31;"),
                ("/app/main.jai", source),
            ],
            true,
        );

        rejects(&mut c, "internal");
    }
}

#[test]
fn library_facades_can_use_private_internals_without_exporting_import_alias() {
    let mut c = compiler(
        &[
            ("/lib/prelude/module.jai", ""),
            (
                "/lib/internal/Hidden/module.jai",
                "Record :: struct { n: int; } secret :: 31;",
            ),
            (
                "/lib/Public/module.jai",
                "#scope_file Impl :: #import \"internal/Hidden\"; #scope_export Record :: Impl.Record; answer :: Impl.secret;",
            ),
            (
                "/app/main.jai",
                "P :: #import \"Public\"; #assert(P.answer == 31); #assert(size_of(P.Record) == 8);",
            ),
        ],
        true,
    );

    succeeds(&mut c);
}

#[test]
fn cached_internal_module_does_not_bypass_origin_check() {
    let mut c = compiler(
        &[
            ("/lib/prelude/module.jai", ""),
            ("/lib/internal/Hidden/module.jai", "secret :: 31;"),
            (
                "/lib/Public/module.jai",
                "#scope_file I :: #import \"internal/Hidden\"; #scope_export answer :: I.secret;",
            ),
            (
                "/app/main.jai",
                "P :: #import \"Public\"; #assert(P.answer == 31); H :: #import \"internal/Hidden\"; #assert(H.secret == 31);",
            ),
        ],
        true,
    );

    rejects(&mut c, "internal");
}

#[test]
fn application_cannot_use_internal_source_as_main() {
    let mut c = compiler(
        &[
            ("/lib/prelude/module.jai", ""),
            ("/lib/internal/Hidden/module.jai", "value :: 31;"),
        ],
        true,
    );
    let error = c
        .compile_program(Path::new("/lib/internal/Hidden/module.jai"))
        .expect_err("internal entry is private");

    assert!(error.message.contains("internal"));
}

#[test]
fn virtual_path_normalization_preserves_consecutive_parent_components() {
    use jaic::sema::FileSystem;
    let fs = VirtualFs::default();

    assert_eq!(
        fs.canonical(Path::new("../../lib/internal/Hidden/module.jai")),
        Path::new("../../lib/internal/Hidden/module.jai")
    );
    assert_eq!(
        fs.canonical(Path::new("../a/../../b")),
        Path::new("../../b")
    );
    assert_eq!(
        fs.canonical(Path::new("/../../lib/./internal/Hidden/module.jai")),
        Path::new("/lib/internal/Hidden/module.jai")
    );
}

#[cfg(unix)]
#[test]
fn native_symlink_cannot_expose_internal_source_as_public_module() {
    use std::os::unix::fs::symlink;
    let root = TempDir::new(&format!("internal-symlink-{}", std::process::id()));

    std::fs::create_dir_all(root.join("lib/internal/Hidden")).unwrap();
    std::fs::create_dir_all(root.join("lib/prelude")).unwrap();
    std::fs::create_dir_all(root.join("app/modules")).unwrap();
    std::fs::write(root.join("lib/prelude/module.jai"), "").unwrap();
    std::fs::write(root.join("lib/internal/Hidden/module.jai"), "secret :: 31;").unwrap();
    let alias = root.join("app/modules/Exposed.jai");

    if alias.symlink_metadata().is_ok() {
        std::fs::remove_file(&alias).unwrap();
    }

    symlink(root.join("lib/internal/Hidden/module.jai"), &alias).unwrap();

    for source in [
        "H :: #import \"Exposed\"; #assert(H.secret == 31);",
        "#load \"modules/Exposed.jai\"; #assert(secret == 31);",
    ] {
        std::fs::write(root.join("app/main.jai"), source).unwrap();
        let mut options = Options::host();

        options.runtime_support = false;
        options.preload = Some(root.join("lib/prelude/module.jai"));
        options.import_paths = vec![root.join("lib")];
        let mut c = Compiler::new(options, Arc::new(jaic::sema::NativeFs));
        let error = c
            .compile_program(&root.join("app/main.jai"))
            .expect_err("canonical internal path must be private");

        assert!(
            error.message.contains("internal"),
            "{}",
            error.render(&c.src.sources)
        );
    }

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn procedure_modification_rejects_unknown_body_record() {
    let mut c = compiler(&[], false);
    let unknown = jaic::sema::Modification {
        body: 999,
        stmts: Vec::new(),
        source: "".into(),
    };

    assert!(c.modify_procedure(unknown).is_err());
}

#[test]
fn import_message_records_describe_actual_source_entry() {
    use jaic::records::{FieldRef, Records};
    let mut c = compiler(
        &[
            ("/lib/M/module.jai", "answer :: 47;"),
            (
                "/app/main.jai",
                "M :: #import \"M\"; #assert(M.answer == 47);",
            ),
        ],
        false,
    );

    succeeds(&mut c);
    let mut records = Records::default();
    let events = c.export_file_events(&mut records);
    let record = events.into_iter().filter(|(kind, _)| *kind == 2).map(|(_, id)| id).find(|&id| matches!(records.field(id, "module_name"), Some(FieldRef::Str(s)) if &**s == b"M")).expect("import event for M");

    assert!(matches!(
        records.field(record, "module_type"),
        Some(FieldRef::Int(4))
    ));
    assert!(
        matches!(records.field(record, "fully_pathed_filename"), Some(FieldRef::Str(s)) if &**s == b"/lib/M/module.jai")
    );
}

#[test]
fn typechecked_events_include_resolved_selected_library_declarations() {
    use jaic::records::{FieldRef, Item, Records};
    let mut c = compiler(
        &[
            ("/lib/prelude/module.jai", ""),
            (
                "/lib/M/module.jai",
                "library_value :: 47; unused_library_value :: unavailable_identifier;",
            ),
            (
                "/app/main.jai",
                "M :: #import \"M\"; application_value :: M.library_value;",
            ),
        ],
        true,
    );

    succeeds(&mut c);
    let mut records = Records::default();
    let message = c.export_typechecked(&mut records).unwrap();
    let Some(FieldRef::List(items)) = records.field(message, "declarations") else {
        panic!("missing declarations");
    };
    let mut names: Vec<Vec<u8>> = items
        .iter()
        .map(|item| {
            let Item::Ref(typed) = item else {
                panic!("invalid typechecked record");
            };
            let Some(FieldRef::Ref(decl)) = records.field(typed, "expression") else {
                panic!("missing expression");
            };
            let Some(FieldRef::Str(name)) = records.field(decl, "name") else {
                panic!("missing declaration name");
            };

            name.to_vec()
        })
        .collect();

    names.sort();
    assert_eq!(
        names,
        vec![b"application_value".to_vec(), b"library_value".to_vec()]
    );
}

#[test]
fn failed_source_loads_cannot_become_successful_cache_hits() {
    let mut c = compiler(&[("/lib/Broken/module.jai", "value :: ;")], false);

    for _ in 0..2 {
        assert!(
            c.load_module(
                "Broken",
                Path::new("/lib/Broken/module.jai"),
                vec![],
                jaic::source::Span::NONE
            )
            .is_err()
        );
    }

    let module = c.new_module("direct", None, vec![]);

    for _ in 0..2 {
        assert!(
            c.load_file(
                Path::new("/lib/Broken/module.jai"),
                module,
                jaic::source::Span::NONE
            )
            .is_err()
        );
    }
}

#[path = "modules/loaded_files.rs"]
mod loaded_files;
#[path = "support/namespace_source.rs"]
mod namespace_source;
#[path = "modules/reexports.rs"]
mod reexports;

#[test]
fn qualified_members_do_not_flatten_private_names_through_using() {
    let files = [
        (
            "/lib/Inner/module.jai",
            "public :: 1; #scope_module hidden :: 2; #scope_file local :: 3;",
        ),
        (
            "/lib/M/module.jai",
            "#scope_module using I :: #import \"Inner\"; R :: struct { x: int; } using r:R;",
        ),
        (
            "/app/main.jai",
            "M :: #import \"M\"; #assert M.I.hidden==2; #assert M.public==1; #assert type_of(M.x)==int; main :: () {}",
        ),
    ];

    succeeds(&mut compiler(&files, false));

    for source in [
        "M :: #import \"M\"; #assert M.hidden==2;",
        "M :: #import \"M\"; #assert M.I.local==3;",
        "#import \"M\"; #assert public==1;",
    ] {
        let mut invalid = files;

        invalid[2].1 = source;
        assert!(
            compiler(&invalid, false)
                .compile_program(Path::new("/app/main.jai"))
                .is_err()
        );
    }
}

#[test]
fn context_additions_from_separate_modules_share_one_field_namespace() {
    for second in ["u32 = 0", "u32 = 9", "u64 = 0"] {
        let bar = format!("#add_context hello_world: {second};");
        let files = [
            ("/lib/Foo/module.jai", "#add_context hello_world:u32=0;"),
            ("/lib/Bar/module.jai", bar.as_str()),
            (
                "/app/main.jai",
                "F :: #import \"Foo\"; B :: #import \"Bar\"; #assert size_of(#Context)>0; main :: () {}",
            ),
        ];

        rejects(
            &mut compiler(&files, false),
            "member `hello_world` is declared more than once",
        );
    }
}

#[test]
fn two_imports_declaring_one_foreign_variable_name_it_once() {
    let declare = "libc :: #system_library \"libc\"; shared_symbol: s32 #elsewhere libc;";
    let files = [
        ("/lib/Foo/module.jai", declare),
        ("/lib/Bar/module.jai", declare),
        (
            "/app/main.jai",
            "#import \"Foo\"; #import \"Bar\"; main :: () { address := *shared_symbol; }",
        ),
    ];

    succeeds(&mut compiler(&files, false));

    let other = [
        ("/lib/Foo/module.jai", declare),
        (
            "/lib/Bar/module.jai",
            "libc :: #system_library \"libc\"; shared_symbol: s64 #elsewhere libc;",
        ),
        ("/app/main.jai", files[2].1),
    ];

    rejects(&mut compiler(&other, false), "`shared_symbol` is ambiguous");
}

#[test]
fn import_arguments_may_depend_on_a_run_that_needs_the_context() {
    let (compiler, result) = test_support::compiler::compile_with_stdlib(
        "#import \"Basic\"()(ENABLE_ASSERT = !RELEASE);\n\
         RELEASE :: #run helper();\n\
         helper :: () -> bool { return true; }\n\
         #assert RELEASE;\n\
         main :: () {}",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&compiler.src.sources));
    }
}

/// Compile `source` against the repository's standard library with compiler workspaces attached,
/// so compile-time code can call `get_build_options`.
fn compile_with_workspaces(source: &str) -> (Compiler, jaic::sema::Result<()>) {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&jaic::sema::NativeFs, &stdlib);
    let fs = Arc::new(jaic::sema::NativeFs);
    let workspaces = jaic::build::Workspaces::new(jaic::build::BuildEnv {
        fs: fs.clone(),
        options: options.clone(),
        backend: None,
        unwritten_output_hint: None,
        command_line: Vec::new(),
        make_host: Box::new(|_, _| Box::new(jaic::interp::NativeHost)),
        report: Box::new(|_, message| panic!("unexpected diagnostic: {message}")),
        observer: None,
    });
    let mut compiler = Compiler::new(options, fs);

    compiler.attach_workspaces(&workspaces);
    let result = compiler.compile_sources(&[jaic::sema::ProgramSource::String(source.into())]);

    (compiler, result)
}

#[test]
fn import_arguments_may_depend_on_a_run_that_allocates() {
    let (compiler, result) = compile_with_workspaces(
        "#import \"Basic\"()(ENABLE_ASSERT = !RELEASE);\n\
         #import \"Compiler\";\n\
         RELEASE :: #run () -> bool { return get_build_options().optimization_level == .RELEASE; }();\n\
         main :: () {}",
    );

    if let Err(error) = result {
        panic!("{}", error.render(&compiler.src.sources));
    }
}

#[test]
fn a_name_declared_under_an_if_that_needs_the_run_using_it_is_a_cycle() {
    let files = [
        (
            "/lib/Gate/module.jai",
            "#module_parameters()(ON := true);\n\
             #if ON { helper :: () -> bool { return true; } } else { helper :: () -> bool { return false; } }",
        ),
        (
            "/lib/User/module.jai",
            "#import \"Gate\";\n\
             ask :: () -> bool { return helper(); }",
        ),
        (
            "/app/main.jai",
            "#import \"User\";\n\
             #import \"Gate\"()(ON = !FLAG);\n\
             FLAG :: #run ask();\n\
             main :: () {}",
        ),
    ];
    let mut c = compiler(&files, false);
    let error = c
        .compile_program(Path::new("/app/main.jai"))
        .expect_err("the run needs `helper`, which needs `FLAG`, which is the run");
    let text = error.render(&c.src.sources);

    assert!(text.contains("circular dependency"), "{text}");
    assert!(
        text.contains("`helper`") && text.contains("`FLAG`"),
        "{text}"
    );
}

#[test]
fn a_module_argument_that_reads_type_info_waits_for_a_struct_being_resolved() {
    // Laying out `One` for the first import's argument resolves `V3`, whose `#modify` runs and so
    // needs Context, which loads the other imports. Their arguments' runs read `V3`, directly or
    // through `first_field`: they wait until it is resolved.
    let main = r#"
        V :: struct(N: int) #modify { return N > 0, "bad"; } { x: float; }
        V3 :: V(3);
        is_v3 :: (info: *Type_Info) -> string {
            if info == cast(*Type_Info) V3 return "V3";
            return "other";
        }
        One :: struct { p: V3; }
        Two :: struct { hp: s32; }
        first_field :: (info: *Type_Info_Struct) -> string { return is_v3(info.members[0].type); }
        A :: #import "Gen"(TEXT = #run is_v3(type_info(One).members[0].type));
        B :: #import "Gen"(TEXT = #run is_v3(type_info(Two).members[0].type));
        C :: #import "Gen"(TEXT = #run first_field(type_info(Two)));
        #assert A.TEXT == "V3" && B.TEXT == "other" && C.TEXT == "other";
        main :: () {}
    "#;
    let files = [
        (
            "/lib/prelude/module.jai",
            test_support::compiler::bootstrap::BOOTSTRAP,
        ),
        ("/lib/Gen/module.jai", "#module_parameters(TEXT: string);"),
        ("/app/main.jai", main),
    ];
    let mut c = compiler(&files, true);

    succeeds(&mut c);
}

/// Name and offset of every member of the program's `#Context`, in layout order.
fn context_layout(c: &Compiler) -> Vec<(String, u64)> {
    let ty = c.ty.context_type.expect("the Context was made");
    let types = &c.ty.types;
    let info = types.struct_info(types.as_struct(ty).unwrap());

    info.fields
        .iter()
        .map(|f| (f.name.map(|n| n.to_string()).unwrap_or_default(), f.offset))
        .collect()
}

fn layout_of(files: &[(&str, &str)]) -> Vec<(String, u64)> {
    let mut c = compiler(files, false);

    succeeds(&mut c);
    context_layout(&c)
}

const CONTEXT_MODULES: [(&str, &str); 3] = [
    (
        "/lib/Alpha/module.jai",
        "#add_context zeta: u8; #add_context mid: u64;",
    ),
    ("/lib/Beta/module.jai", "#add_context beta_flag: u16;"),
    ("/lib/Gamma/module.jai", "#add_context alpha_count: u32;"),
];

fn with_main(main: &str) -> Vec<(&str, &str)> {
    let mut files = CONTEXT_MODULES.to_vec();

    files.push(("/app/main.jai", main));
    files
}

#[test]
fn context_layout_does_not_depend_on_import_order() {
    let forward = layout_of(&with_main(
        "A :: #import \"Alpha\"; B :: #import \"Beta\"; G :: #import \"Gamma\"; #assert size_of(#Context)>0; main :: () {}",
    ));
    let reversed = layout_of(&with_main(
        "G :: #import \"Gamma\"; B :: #import \"Beta\"; A :: #import \"Alpha\"; #assert size_of(#Context)>0; main :: () {}",
    ));
    let unnamed = layout_of(&with_main(
        "#import \"Beta\"; #import \"Alpha\"; #import \"Gamma\"; #assert size_of(#Context)>0; main :: () {}",
    ));

    for name in ["zeta", "mid", "beta_flag", "alpha_count"] {
        assert!(
            forward.iter().any(|(n, _)| n == name),
            "{name} in {forward:?}"
        );
    }

    assert_eq!(forward, reversed);
    assert_eq!(forward, unnamed);
}

#[test]
fn context_layout_does_not_depend_on_the_root_program() {
    // A program and a library built from the same modules differ in what the root imports first.
    let program = layout_of(&with_main(
        "A :: #import \"Alpha\"; B :: #import \"Beta\"; G :: #import \"Gamma\"; #assert size_of(#Context)>0; main :: () {}",
    ));
    let library = layout_of(
        &with_main("#load \"/app/lib.jai\"; #assert size_of(#Context)>0; main :: () {}")
            .into_iter()
            .chain([(
                "/app/lib.jai",
                "G :: #import \"Gamma\"; B :: #import \"Beta\"; A :: #import \"Alpha\";",
            )])
            .collect::<Vec<_>>(),
    );

    assert_eq!(program, library);
}

#[test]
fn context_layout_does_not_depend_on_when_a_module_loads() {
    let early = layout_of(&with_main(
        "A :: #import \"Alpha\"; B :: #import \"Beta\"; G :: #import \"Gamma\"; #assert size_of(#Context)>0; main :: () {}",
    ));
    // The first two modules are named in an `#insert`ed string and the third in a loaded file,
    // all after an `#assert` asked for the Context.
    let late = layout_of(&with_main(
        "#assert size_of(#Context)>0; #insert \"A :: #import \\\"Alpha\\\"; B :: #import \\\"Beta\\\";\"; #load \"/app/more.jai\"; main :: () {}",
    ).into_iter().chain([("/app/more.jai", "G :: #import \"Gamma\";")]).collect::<Vec<_>>());

    assert_eq!(early, late);
}

#[test]
fn context_members_named_underscore_keep_their_place_whatever_the_load_order() {
    let layout = |loads: &str| {
        layout_of(&[
            ("/lib/Alpha/module.jai", loads),
            ("/lib/Alpha/a.jai", "#add_context _: u8;"),
            ("/lib/Alpha/b.jai", "#add_context _: u64;"),
            ("/lib/Beta/module.jai", "#add_context _: u16;"),
            (
                "/app/main.jai",
                "#import \"Alpha\"; #import \"Beta\"; #assert size_of(#Context)>0; main :: () {}",
            ),
        ])
    };
    let reversed_imports = layout_of(&[
        ("/lib/Alpha/module.jai", "#load \"a.jai\"; #load \"b.jai\";"),
        ("/lib/Alpha/a.jai", "#add_context _: u8;"),
        ("/lib/Alpha/b.jai", "#add_context _: u64;"),
        ("/lib/Beta/module.jai", "#add_context _: u16;"),
        (
            "/app/main.jai",
            "#import \"Beta\"; #import \"Alpha\"; #assert size_of(#Context)>0; main :: () {}",
        ),
    ]);
    let forward = layout("#load \"a.jai\"; #load \"b.jai\";");

    assert_eq!(forward, layout("#load \"b.jai\"; #load \"a.jai\";"));
    assert_eq!(forward, reversed_imports);
}

#[test]
fn a_context_member_declared_after_the_layout_was_used_goes_after_the_others() {
    let mut c = compiler(
        &with_main("B :: #import \"Beta\"; #assert size_of(#Context)>0; main :: () {}"),
        false,
    );

    succeeds(&mut c);
    let before = context_layout(&c);

    c.add_source(&jaic::sema::ProgramSource::String(
        "#add_context late: bool;".into(),
    ))
    .expect("a late member extends the Context");
    let after = context_layout(&c);

    assert_eq!(
        &after[..before.len()],
        &before[..],
        "offsets of earlier members hold"
    );
    assert_eq!(after.last().map(|(name, _)| name.as_str()), Some("late"));
}
