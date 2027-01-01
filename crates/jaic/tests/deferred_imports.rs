//! An `#import` of a library file waits until a name needs its module, and what a program means does
//! not depend on it: a module that does something when it is loaded is loaded, and a lookup sees
//! every declaration it would have seen, however the module's file is laid out.
//!
//! Ours: jaic's own compile pipeline
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::{Compiler, DeadCode, FileSystem, NativeFs, Options, ProgramSource};

/// The standard library, with more modules whose files are in memory. One is named by its module,
/// for `module.jai`, or by its module and file.
struct WithModules(Vec<(PathBuf, String)>);

impl WithModules {
    fn text(&self, path: &Path) -> Option<&str> {
        self.0
            .iter()
            .find(|(file, _)| path == file)
            .map(|(_, text)| text.as_str())
    }
}

impl WithModules {
    fn holds(&self, folder: &Path) -> bool {
        self.0.iter().any(|(file, _)| file.parent() == Some(folder))
    }
}

impl FileSystem for WithModules {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        match self.text(path) {
            Some(text) => Some(text.as_bytes().to_vec()),
            None => NativeFs.read(path),
        }
    }

    fn is_file(&self, path: &Path) -> bool {
        self.text(path).is_some() || NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.holds(path) || NativeFs.is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        if self.holds(path) {
            return vec![("module.jai".into(), false)];
        }

        NativeFs.list_dir(path)
    }
}

/// Compiles `program` with the library's modules and `modules`, each a name and a text.
fn compile(program: &str, modules: &[(&str, &str)], dead_code: DeadCode) -> Compiler {
    let (compiler, error) = attempt(program, modules, dead_code);

    assert!(
        error.is_none(),
        "{modules:#?}\n{}",
        error.unwrap_or_default()
    );
    compiler
}

/// The compile that `compile` makes, and the error it ends with.
fn attempt(
    program: &str,
    modules: &[(&str, &str)],
    dead_code: DeadCode,
) -> (Compiler, Option<String>) {
    let stdlib = test_support::repo::stdlib();
    let fs = Arc::new(WithModules(
        modules
            .iter()
            .map(|(name, text)| {
                let mut path = stdlib.join(name);

                if path.extension().is_none() {
                    path.push("module.jai");
                }

                (path, (*text).to_owned())
            })
            .collect(),
    ));
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&*fs, &stdlib);
    options.dead_code = dead_code;

    let mut compiler = Compiler::new(options, fs);

    compiler
        .ct
        .interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));

    let result = compiler.compile_sources(&[ProgramSource::String(program.into())]);
    let error = result
        .err()
        .map(|error| error.render(&compiler.src.sources));

    (compiler, error)
}

/// Whether the module `name` was loaded.
fn loaded(compiler: &Compiler, name: &str) -> bool {
    compiler
        .src
        .sources
        .files()
        .any(|file| file.ends_with(Path::new(name).join("module.jai")))
}

/// Checks that `program` compiles, with the imports of the library that can wait and with none that
/// does.
fn means_the_same(program: &str, modules: &[(&str, &str)]) {
    compile(program, modules, DeadCode::ModulesOnly);
    compile(program, modules, DeadCode::None);
}

#[test]
fn a_module_is_loaded_when_a_name_needs_it() {
    let modules = [
        (
            "Facade",
            "#import \"Needed\";\n#import \"Other\";\nN :: #import \"Named\";\n\nuse :: () -> int {\n    return needed();\n}\n\nleave :: () -> int {\n    return other() + N.named();\n}\n",
        ),
        ("Needed", "needed :: () -> int { return 1; }\n"),
        ("Other", "other :: () -> int { return 1; }\n"),
        ("Named", "named :: () -> int { return 1; }\n"),
    ];
    let compiler = compile(
        "#import \"Facade\";\nmain :: () { use(); }\n",
        &modules,
        DeadCode::ModulesOnly,
    );

    assert!(loaded(&compiler, "Needed"));
    assert!(!loaded(&compiler, "Other"));
    assert!(!loaded(&compiler, "Named"));

    let read: Vec<_> = compiler.read_files().collect();

    for name in ["Needed", "Other", "Named"] {
        // What decided that the module is not needed is what the compile read.
        assert!(
            read.iter()
                .any(|file| file.ends_with(format!("{name}/module.jai"))),
            "{name}"
        );
    }

    let compiler = compile(
        "#import \"Facade\";\nmain :: () { leave(); }\n",
        &modules,
        DeadCode::ModulesOnly,
    );

    assert!(!loaded(&compiler, "Needed"));
    assert!(loaded(&compiler, "Other"));
    assert!(loaded(&compiler, "Named"));
}

#[test]
fn a_module_that_does_something_is_loaded_however_it_is_laid_out() {
    for text in [
        "f :: () { } #add_context odd_member: int = 5;",
        "        #add_context odd_member: int = 5;",
        "S :: struct { a: string = \"}\"; } #add_context odd_member: int = 5;",
        "#if OS == .WINDOWS { } else { #add_context odd_member: int = 5; }",
        "FLAG :: true; #if FLAG { f :: () { } #add_context odd_member: int = 5; }",
    ] {
        let modules = [
            ("Facade", "#import \"Between\";\n"),
            ("Between", "    #import \"Odd\"; between :: 1;"),
            ("Odd", text),
        ];

        means_the_same(
            "#import \"Basic\";\n#import \"Facade\";\n#run assert(context.odd_member == 5);\nmain :: () { }\n",
            &modules,
        );
    }

    for text in [
        "f :: () { } #run f();",
        "f :: () {\n        } x: int; #insert \"inserted :: 1;\";",
        "#if OS == .WINDOWS { #run g(); } else { f :: () { } #run f(); }",
        "#program_export f :: () { }",
        "f :: ()\n#program_export\n{ }",
    ] {
        let compiler = compile(
            "#import \"Facade\";\nmain :: () { }\n",
            &[("Facade", "#import \"Odd\";\n"), ("Odd", text)],
            DeadCode::ModulesOnly,
        );

        assert!(loaded(&compiler, "Odd"), "{text}");
    }
}

/// Loading a module evaluates its `#if` conditions, what it opens with `using` and the values of
/// its parameters and imports, which may run code, and every `#assert` that is no check of a layout.
#[test]
fn a_module_that_runs_code_to_be_loaded_is_loaded() {
    for text in [
        "#assert yes(); yes :: () -> bool { return true; }",
        "#assert #run yes(); yes :: () -> bool { return true; }",
        "#assert 1 == 1;",
        "#if yes() { a :: 1; } yes :: () -> bool { return true; }",
        "#if #run yes() a :: 1; yes :: () -> bool { return true; }",
        "#if ONE == 1 { a :: 1; } ONE :: one(); one :: () -> int { return 1; }",
        "#if one() == { case 1; a :: 1; } one :: () -> int { return 1; }",
        "E :: enum { V :: #run one(); } using E; one :: () -> int { return 1; }",
        "using E :: enum { V :: ONE; } ONE :: one(); one :: () -> int { return 1; }",
        "using x: S; S :: struct { a: int = #run one(); } one :: () -> int { return 1; }",
        "#module_parameters(N := #run one()); one :: () -> int { return 1; }",
        "#module_parameters(N := one()); one :: () -> int { return 1; }",
        "#import \"Takes\"(N = #run one()); one :: () -> int { return 1; }",
        "#assert size_of(*void) == 4 || size_of(*void) == 8; a :: 1;",
        "using,map(same) E :: enum { V; } same :: (name: string) -> string { return name; }",
    ] {
        let modules = [
            ("Facade", "#import \"Odd\";\n"),
            ("Odd", text),
            ("Takes", "#module_parameters(N := 0);"),
        ];
        let compiler = compile(
            "#import \"Facade\";\nmain :: () { }\n",
            &modules,
            DeadCode::ModulesOnly,
        );

        assert!(loaded(&compiler, "Odd"), "{text}");
    }
}

/// A constant that a condition reads may be declared in any file of the module.
#[test]
fn a_constant_of_another_file_of_the_module_is_asked() {
    for (value, waits) in [("false", true), ("one() == 2", false)] {
        let flag = format!("FLAG :: {value}; one :: () -> int {{ return 1; }}");
        let modules = [
            ("Facade", "#import \"Odd\";\n"),
            ("Odd", "#load \"flag.jai\"; #load \"rest.jai\";"),
            ("Odd/rest.jai", "#if FLAG { a :: 1; }"),
            ("Odd/flag.jai", flag.as_str()),
        ];

        let compiler = compile(
            "#import \"Facade\";\nmain :: () { }\n",
            &modules,
            DeadCode::ModulesOnly,
        );

        assert_eq!(!loaded(&compiler, "Odd"), waits, "{value}");
    }
}

#[test]
fn an_assert_on_a_constant_of_another_file_holds_or_loads_the_module() {
    for (value, waits) in [("false", true), ("true", false)] {
        let flag = format!("FLAG :: {value};");
        let modules = [
            ("Facade", "#import \"Odd\";\n"),
            ("Odd", "#assert !FLAG; #load \"flag.jai\";"),
            ("Odd/flag.jai", flag.as_str()),
        ];
        let (compiler, error) = attempt(
            "#import \"Facade\";\nmain :: () { }\n",
            &modules,
            DeadCode::ModulesOnly,
        );

        assert_eq!(error.is_none(), waits, "{value}");
        assert_eq!(!loaded(&compiler, "Odd"), waits, "{value}");
    }
}

#[test]
fn an_assert_on_a_parameter_is_checked_when_arguments_are_given() {
    let (_, error) = attempt(
        "#import \"Facade\";\nmain :: () { used(); }\n",
        &[
            ("Facade", "#import \"Odd\"(OFF = true);\nused :: () { }\n"),
            ("Odd", "#module_parameters(OFF := false); #assert !OFF;"),
        ],
        DeadCode::ModulesOnly,
    );

    assert!(error.is_some_and(|error| error.contains("#assert failed")));
}

#[test]
fn an_assert_of_a_module_nothing_names_still_fails() {
    for text in [
        "#assert false;",
        "#assert 1 == 2;",
        "NO :: false; #assert NO;",
        "#assert OS != .NONE && size_of(int) == 4;",
        "#if true { #assert(false, \"no\"); }",
    ] {
        let (_, error) = attempt(
            "#import \"Facade\";\nmain :: () { used(); }\n",
            &[
                ("Facade", "#import \"Odd\";\nused :: () { }\n"),
                ("Odd", text),
            ],
            DeadCode::ModulesOnly,
        );
        let error = error.unwrap_or_else(|| panic!("{text} was not checked"));

        assert!(error.contains("#assert failed"), "{text}\n{error}");
    }
}

/// Layout checks wait for a use of their type, except where typed code can be exported.
#[test]
fn a_layout_check_runs_with_its_module_where_typed_code_is_exported() {
    let modules = [
        ("Facade", "#import \"Odd\";\nused :: () { }\n"),
        ("Odd", "#assert(size_of(S) == 99); S :: struct { a: s32; }"),
    ];
    let program = "#import \"Facade\";\nmain :: () { used(); }\n";

    compile(program, &modules, DeadCode::ModulesOnly);

    let (_, error) = attempt(
        &format!(
            "{program}#import \"Compiler\";\nlook :: (code: Code) {{ compiler_get_nodes(code); }}\n"
        ),
        &modules,
        DeadCode::ModulesOnly,
    );

    assert!(error.is_some_and(|error| error.contains("#assert failed")));
}

/// What a module evaluates when it is loaded and can run nothing does not make it load.
#[test]
fn a_module_that_only_reads_constants_to_be_loaded_waits() {
    for text in [
        "#assert OS != .NONE; a :: 1;",
        "#assert(size_of(S) == 4); S :: struct { a: s32; }",
        "FLAG :: true; OTHER :: !FLAG || size_of(*void) == 4; #if OTHER { a :: 1; } else { b :: 2; }",
        "#module_parameters(DEBUG := false, Kind := 1); #if DEBUG && Kind == 2 { a :: 1; }",
        "using E :: enum u32 { A :: cast(u32) 1; B :: A | 2; C; }",
        "N :: #import \"Other\"; using N;",
        "#module_parameters(OFF := false); #assert !OFF; #assert OS != .NONE \"why\";",
        "#assert size_of(S) == 4; #assert(align_of(S) == 4, \"why\"); S :: struct { a: s32; }",
        "Kind :: enum { A; B; } kind :: Kind.A; #if kind == .B { a :: 1; } #if #exists(a) { b :: 1; }",
        "a :: () { #assert false; } B :: note(); note :: () -> int { return 1; }",
    ] {
        let modules = [
            ("Facade", "#import \"Odd\";\n"),
            ("Odd", text),
            ("Other", "other :: 1;"),
        ];
        let compiler = compile(
            "#import \"Facade\";\nmain :: () { }\n",
            &modules,
            DeadCode::ModulesOnly,
        );

        assert!(!loaded(&compiler, "Odd"), "{text}");
    }
}

#[test]
fn a_lookup_that_has_a_match_still_sees_those_of_a_module_that_waits() {
    // One overload matches the call in the module itself, and a better one waits.
    means_the_same(
        "#import \"Basic\";\n#import \"Facade\";\n#run assert(both() == 12);\nmain :: () { }\n",
        &[
            (
                "Facade",
                "#import \"Odd\";\n\npick :: (a: $T) -> int {\n    return 1;\n}\n\nboth :: () -> int {\n    return pick(\"x\") * 10 + pick(1);\n}\n",
            ),
            (
                "Odd",
                "unrelated :: () { } pick :: (a: int) -> int { return 2; }",
            ),
        ],
    );
    // The same with both in modules that wait, one behind another that shows it.
    means_the_same(
        "#import \"Basic\";\n#import \"Facade\";\n#run assert(both() == 12);\nmain :: () { }\n",
        &[
            (
                "Facade",
                "#import \"First\";\n#import \"Second\";\n\nboth :: () -> int {\n    return pick(\"x\") * 10 + pick(1);\n}\n",
            ),
            ("First", "pick :: (a: $T) -> int { return 1; }"),
            ("Second", "x: int; using,only(pick) #import \"Odd\";"),
            ("Odd", "a :: 1; pick :: (a: int) -> int { return 2; }"),
        ],
    );
}

#[test]
fn operators_and_conditional_declarations_of_a_waiting_module_are_found() {
    means_the_same(
        "#import \"Basic\";\n#import \"Facade\";\n#run assert(sum() == 7);\nmain :: () { }\n",
        &[
            (
                "Facade",
                "#import \"Shape\";\n#import \"Odd\";\n\nsum :: () -> int {\n    v := Shape.{3};\n\n    return (v + v).x + CHOSEN;\n}\n",
            ),
            ("Shape", "Shape :: struct { x: int; }"),
            (
                "Odd",
                "#import \"Shape\"; f :: () { } operator + :: (a: Shape, b: Shape) -> Shape { return .{a.x + b.x}; } #if OS == .WINDOWS { CHOSEN :: 100; } else { #if true { CHOSEN :: 1; } }",
            ),
        ],
    );
}

/// A module that a lookup loads imports others in turn, and the names under a plain `#if` of theirs are
/// there when they are looked for.
#[test]
fn a_module_that_a_lookup_loads_through_another_is_expanded() {
    for import in ["#import \"Inner\";", "using I :: #import \"Inner\";"] {
        means_the_same(
            "#import \"Basic\";\n#import \"Facade\";\nmain :: () { print(\"%\", use()); }\n",
            &[
                (
                    "Facade",
                    "#import \"Middle\";\n\nuse :: () -> int {\n    return middle();\n}\n",
                ),
                (
                    "Middle",
                    &format!("{import}\n\nmiddle :: () -> int {{\n    return inner();\n}}\n"),
                ),
                (
                    "Inner",
                    "inner :: () -> int {\n    return chosen();\n}\n\n#if OS == .WINDOWS {\n    chosen :: () -> int { return 1; }\n} else {\n    chosen :: () -> int { return 2; }\n}\n",
                ),
            ],
        );
    }
}

/// What a lookup loads is not something the procedures that failed before it wait for: trying them
/// again would report the errors in another order.
#[test]
fn the_first_error_is_the_first_in_the_file() {
    for dead_code in [DeadCode::ModulesOnly, DeadCode::None] {
        let (_, error) = attempt(
            "a :: () { assert(true); }\nb :: () { free(null); }\n",
            &[],
            dead_code,
        );
        let error = error.expect("neither name is imported");

        assert!(error.contains("unknown identifier `assert`"), "{error}");
    }
}

// A lookup can reach a module's imports while the module is being loaded for it, before the
// expansion that decides which of them wait has come to the module.
#[test]
fn a_lookup_ahead_of_expansion_leaves_the_imports_it_passes_unloaded() {
    let modules = [
        (
            "Facade",
            "using #import \"Other\";\nusing #import \"Needed\";\n",
        ),
        ("Needed", "WIDE :: true;\n"),
        ("Other", "unused :: () {}\n"),
    ];
    let compiler = compile(
        "#import \"Facade\";\n#if WIDE { W :: 1; } else { W :: 2; }\nmain :: () {}\n",
        &modules,
        DeadCode::ModulesOnly,
    );

    assert!(loaded(&compiler, "Needed"));
    assert!(!loaded(&compiler, "Other"));
}
