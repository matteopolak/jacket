//! Standard library procedure bodies and constant values are parsed when first used, the
//! program's own at once.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::ast::ExprKind;
use jaic::sema::procs::BodyState;
use jaic::sema::scope::EntityKind;
use jaic::sema::{Compiler, DeadCode, FileSystem, NativeFs, Options, ProgramSource, SharedFs};

/// The standard library, with one more module whose file is in memory.
struct WithModule {
    module: PathBuf,
    text: &'static str,
}

impl FileSystem for WithModule {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        if path == self.module.join("module.jai") {
            return Some(self.text.as_bytes().to_vec());
        }

        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        path == self.module.join("module.jai") || NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        path == self.module || NativeFs.is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        if path == self.module {
            return vec![("module.jai".into(), false)];
        }

        NativeFs.list_dir(path)
    }
}

fn compiler(fs: SharedFs) -> Compiler {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&*fs, &stdlib);
    let mut compiler = Compiler::new(options, fs);

    compiler
        .ct
        .interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));
    compiler
}

fn compile(program: &str) -> Compiler {
    let mut compiler = compiler(Arc::new(NativeFs));

    compiler
        .compile_sources(&[ProgramSource::String(program.into())])
        .unwrap_or_else(|error| panic!("{}", error.render(&compiler.src.sources)));
    compiler
}

/// Compiles `program` with a library module `Lazy_Values` made of `module`: the rendered
/// error, if any.
fn compile_with_module(module: &'static str, program: &str) -> Option<String> {
    let fs = WithModule {
        module: test_support::repo::stdlib().join("Lazy_Values"),
        text: module,
    };
    let mut compiler = compiler(Arc::new(fs));

    compiler
        .compile_sources(&[ProgramSource::String(program.into())])
        .err()
        .map(|error| error.render(&compiler.src.sources))
}

const BROKEN: &str = "fine :: 1 + 2;\nbroken :: 3 + ;\n";

#[test]
fn a_syntax_error_in_an_unused_library_value_is_not_reported() {
    let error = compile_with_module(
        BROKEN,
        "#import \"Lazy_Values\";\nmain :: () { x := fine; }\n",
    );

    assert_eq!(error, None);
}

#[test]
fn a_syntax_error_in_a_library_value_is_reported_where_it_is_used() {
    let error = compile_with_module(
        BROKEN,
        "#import \"Lazy_Values\";\nmain :: () { x := broken; }\n",
    )
    .expect("the value does not parse");

    assert!(error.contains("Lazy_Values"), "{error}");
    assert!(error.contains("broken :: 3 + ;"), "{error}");
}

const BROKEN_VARIABLES: &str = "fine := 1 + 2;\nbroken: [] int = int.[1, 2 3];\n";

#[test]
fn a_syntax_error_in_an_unused_library_variable_is_not_reported() {
    let error = compile_with_module(
        BROKEN_VARIABLES,
        "#import \"Lazy_Values\";\nmain :: () { x := fine; }\n",
    );

    assert_eq!(error, None);
}

#[test]
fn a_syntax_error_in_a_library_variable_is_reported_as_in_the_programs_own() {
    let used = compile_with_module(
        BROKEN_VARIABLES,
        "#import \"Lazy_Values\";\nmain :: () { x := broken; }\n",
    )
    .expect("the value does not parse");
    let mut own = compiler(Arc::new(NativeFs));
    let own = own
        .compile_sources(&[ProgramSource::String(format!(
            "{BROKEN_VARIABLES}main :: () {{ x := broken; }}\n"
        ))])
        .expect_err("the program does not parse");

    assert!(used.contains(&own.message), "{used}\n{}", own.message);
    assert!(used.contains("module.jai:2:28"), "{used}");
    assert!(used.contains("broken: [] int = int.[1, 2 3];"), "{used}");
}

#[test]
fn only_the_library_values_a_program_uses_are_parsed() {
    let compiler = compile("#import \"Basic\";\nmain :: () { print(\"%\\n\", 1); }\n");
    let stdlib = test_support::repo::stdlib();
    let mut pending = Vec::new();
    let mut parsed = Vec::new();

    for entity in &compiler.ns.entities {
        let EntityKind::Decl {
            decl, ..
        } = &entity.kind
        else {
            continue;
        };
        let path = compiler.src.sources.get(entity.span.file).path.to_path();

        if !path.starts_with(&stdlib) {
            continue;
        }

        if decl.value.is_pending() {
            pending.push(entity.name.as_str());
        } else {
            parsed.push(entity.name.as_str());
        }
    }

    for used in ["print", "write_string"] {
        assert!(parsed.contains(&used), "{used} is used and must be parsed");
    }

    for unused in ["__jaic_float128_add", "__jaic_float16_add"] {
        assert!(
            pending.contains(&unused),
            "{unused} is not used and must stay unparsed"
        );
    }
}

/// A build that keeps the program's unused procedures looks at every declaration for the
/// program's own, which leaves the library's values unparsed.
#[test]
fn looking_for_the_programs_own_procedures_parses_no_library_value() {
    let pending = |dead_code: DeadCode| {
        let mut compiler = compiler(Arc::new(NativeFs));

        compiler.options.dead_code = dead_code;
        compiler
            .compile_sources(&[ProgramSource::String(
                "#import \"Basic\";\n\
                 #if OS == .WINDOWS { #import \"Windows\"; } else #if OS == .MACOS { #import \"macOS\"; } else { #import \"Linux\"; }\n\
                 main :: () { }\nunused :: () { }\n"
                    .into(),
            )])
            .unwrap_or_else(|error| panic!("{}", error.render(&compiler.src.sources)));
        compiler.lower_source_bodies();
        compiler
            .ns
            .entities
            .iter()
            .filter(|entity| match &entity.kind {
                EntityKind::Decl {
                    decl, ..
                } => decl.value.is_pending(),
                _ => false,
            })
            .count()
    };
    let all = pending(DeadCode::All);
    let modules = pending(DeadCode::ModulesOnly);

    assert!(all > 1000, "{all} values are left for later");
    assert_eq!(modules, all);
}

#[test]
fn only_the_library_bodies_a_program_uses_are_parsed() {
    let compiler = compile(
        "#import \"Basic\";\nunused :: () { x := 1; }\nmain :: () { print(\"%\\n\", 1); }\n",
    );
    let stdlib = test_support::repo::stdlib();
    let mut unparsed = Vec::new();
    let mut parsed = Vec::new();

    for entity in &compiler.ns.entities {
        let EntityKind::Decl {
            decl, ..
        } = &entity.kind
        else {
            continue;
        };
        let Some(ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) else {
            continue;
        };

        if !lit.has_body() {
            continue;
        }

        let path = compiler.src.sources.get(entity.span.file).path.to_path();
        let name = entity.name.as_str();

        if !path.starts_with(&stdlib) {
            assert!(!lit.body_pending(), "{name} is the program's own");
        } else if lit.body_pending() {
            unparsed.push(name);
        } else {
            parsed.push(name);
        }
    }

    for (_, p) in compiler.pr.iter() {
        if p.body_state == BodyState::Done {
            assert!(!p.lit.body_pending(), "{} was lowered", p.name.as_str());
        }
    }

    assert!(parsed.contains(&"print"), "a called procedure is parsed");
    assert!(
        unparsed.contains(&"bits_of"),
        "soft-numbers is loaded and unused on the host"
    );
}

const LAYOUT_CHECKS: &str = "Good :: struct { x: s64; }\n\
    #assert(size_of(Good) == 8);\n\
    Bad :: struct { x: s64; }\n\
    #assert(size_of(Bad) == 4);\n\
    #assert(offset_of(Bad, \"x\") == 0);\n";

#[test]
fn a_library_layout_check_runs_when_its_type_is_used() {
    let unused = compile_with_module(
        LAYOUT_CHECKS,
        "#import \"Lazy_Values\";\nmain :: () { x: Good; }\n",
    );

    assert_eq!(unused, None);

    let used = compile_with_module(
        LAYOUT_CHECKS,
        "#import \"Lazy_Values\";\nmain :: () { x: Bad; }\n",
    )
    .expect("the check does not hold");
    let mut own = compiler(Arc::new(NativeFs));
    let own = own
        .compile_sources(&[ProgramSource::String(format!(
            "{LAYOUT_CHECKS}main :: () {{ x: Bad; }}\n"
        ))])
        .expect_err("the check does not hold");

    assert!(used.contains(&own.message), "{used}\n{}", own.message);
    assert!(used.contains("module.jai:4:9"), "{used}");
}

#[test]
fn a_syntax_error_in_a_library_layout_check_is_reported_whether_or_not_its_type_is_used() {
    let error = compile_with_module(
        "Unused :: struct { x: s64; }\n#assert(size_of(Unused) == );\n",
        "#import \"Lazy_Values\";\nmain :: () { }\n",
    )
    .expect("the check does not parse");

    assert!(error.contains("module.jai:2:28"), "{error}");
}

/// The `Type_Info` of a struct does not need the line the struct is declared on: only
/// `compiler_get_struct_location` asks for it.
#[test]
fn describing_a_struct_finds_no_lines_of_its_file() {
    let fs = WithModule {
        module: test_support::repo::stdlib().join("Lazy_Values"),
        text: "Described :: struct { x: int; }\n",
    };
    let mut compiler = compiler(Arc::new(fs));

    compiler
        .compile_sources(&[ProgramSource::String(
            "#import \"Lazy_Values\";
main :: () { info := type_info(Described); }"
                .into(),
        )])
        .unwrap_or_else(|error| panic!("{}", error.render(&compiler.src.sources)));

    let sources = &compiler.src.sources;
    let file = (0..sources.len() as u32)
        .map(|id| sources.get(jaic::source::FileId(id)))
        .find(|file| file.text.contains("Described :: struct"))
        .unwrap();

    assert!(!file.has_lines());
}

/// Allocates, fills arrays and writes plain text, with all their checks, and formats nothing.
const FORMATS_NOTHING: &str = r#"
    #import "Basic";
    main :: () {
        values: [..] int;
        array_add(*values, 3);
        array_reserve(*values, 100);
        array_free(values);
        value := New(int);
        free(value);
        text := copy_string("text");
        free(text);
        scratch := talloc(8);
        reset_temporary_storage();
        write_string("done\n");
    }
"#;

#[test]
fn a_program_that_formats_nothing_is_not_built_with_the_formatter() {
    for program in ["main :: () {}", FORMATS_NOTHING] {
        let compiler = compile(program);
        let formatting: Vec<&str> = compiler
            .pr
            .iter()
            .filter(|(_, proc)| proc.body_state == BodyState::Done)
            .map(|(_, proc)| proc.name.as_str())
            .filter(|name| ["assert_helper", "tprint", "print_to_builder"].contains(name))
            .collect();

        assert_eq!(formatting, [""; 0], "{program}");
    }
}
