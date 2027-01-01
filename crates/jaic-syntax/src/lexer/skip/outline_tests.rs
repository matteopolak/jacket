//! An outline holds every name, import and effect that the parse of the file does.
use std::path::Path;

use super::outline::{ImportKind, Names, Outline, name_key};
use super::tests::jai_files;
use crate::ast::{DeclKind, Expr, ExprKind, ImportSource, Stmt, StmtKind};
use crate::lexer::PlatformTarget;
use crate::parser::parse_file_for_target;
use crate::source::FileId;

/// What an outline of a file lacks that the file's statements have.
struct Missing<'a> {
    outline: &'a Outline,
    names: &'a Names,
    found: Vec<String>,
}

impl Missing<'_> {
    fn effect(&mut self, what: &str) {
        self.found.push(format!("acts: {what}"));
    }

    fn name(&mut self, name: &str) {
        if !self.names.may_declare(name_key(name)) {
            self.found.push(format!("name: {name}"));
        }
    }

    fn import(&mut self, source: &ImportSource, reexported: bool) {
        let (kind, path) = match source {
            ImportSource::Module(path) => (ImportKind::Module, path),
            ImportSource::File(path) => (ImportKind::File, path),
            ImportSource::Dir(path) => (ImportKind::Dir, path),
            ImportSource::String(_) => return self.effect("an import of text"),
        };
        let known = self.outline.imports.iter().any(|import| {
            (import.kind, &*import.path) == (kind, &**path) && (import.reexported || !reexported)
        });

        if !known {
            self.found.push(format!("import: {path}"));
        }
    }

    fn statements(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.statement(stmt);
        }
    }

    fn statement(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Decl(decl) => {
                for name in &decl.names {
                    self.name(name.name.as_str());
                }

                if decl.is_exported() {
                    self.effect("an exported declaration");
                }

                if decl.using && decl.kind != DeclKind::Const && !self.names.open {
                    self.effect("a `using` variable");
                }

                self.value(decl.value.get());
            }
            StmtKind::StaticIf(branches) => {
                // The parser of a library file works out what the target decides.
                let holds = match branches.cond.kind {
                    ExprKind::Bool(holds) => Some(holds),
                    _ => None,
                };

                if holds != Some(false) {
                    self.statements(&branches.then_branch);
                }

                if holds != Some(true) {
                    self.statements(&branches.else_branch);
                }
            }
            StmtKind::StaticSwitch(switch) => {
                for case in &switch.cases {
                    self.statements(&case.body);
                }
            }
            StmtKind::Import(import) => {
                if let Some(name) = import.name.filter(|_| !import.is_expression()) {
                    self.name(name.name.as_str());
                }

                self.import(&import.source, import.using.is_some());
            }
            StmtKind::Load {
                path, ..
            } => {
                if !self.outline.loads.iter().any(|load| **load == **path) {
                    self.found.push(format!("load: {path}"));
                }
            }
            StmtKind::ModuleParameters(parameters) => {
                for param in parameters.params.iter().chain(&parameters.runtime_params) {
                    if let Some(name) = param.name {
                        self.name(name.name.as_str());
                    }
                }

                if let Some(body) = &parameters.body {
                    self.statements(&body.stmts);
                }
            }
            StmtKind::Using(_) if self.names.open => {}
            StmtKind::Assert(_) | StmtKind::Scope(_) | StmtKind::Empty => {}
            StmtKind::Directive(directive)
                if directive.kind.is_library()
                    && !directive
                        .flags
                        .iter()
                        .any(|f| f.name.as_str() == "link_always") => {}
            other => self.effect(&format!("{other:?}").chars().take(60).collect::<String>()),
        }
    }

    /// The effects of a declaration's value.
    fn value(&mut self, value: Option<&Expr>) {
        let Some(value) = value else {
            return;
        };

        match &value.kind {
            ExprKind::Proc(proc) if proc.header.flags.program_export.is_some() => {
                self.effect("an exported procedure");
            }
            ExprKind::UnknownDirective(directive)
                if directive
                    .flags
                    .iter()
                    .any(|f| f.name.as_str() == "link_always") =>
            {
                self.effect("a library that is always linked");
            }
            _ => {}
        }
    }
}

/// What the outline of `text` lacks.
fn missing(text: &str, target: PlatformTarget) -> Vec<String> {
    let (outline, names) = Outline::of(text.as_bytes(), target);

    if outline.acts {
        return Vec::new();
    }

    let file = parse_file_for_target(FileId(0), &text.into(), target)
        .unwrap_or_else(|error| panic!("{}", error.message));
    let mut missing = Missing {
        outline: &outline,
        names: &names,
        found: Vec::new(),
    };

    missing.statements(&file.stmts);
    missing.found
}

/// `text` with every line indented as `indent` says, when nothing in it is a here-string, whose
/// lines are its value.
fn laid_out(text: &str, indent: impl Fn(usize) -> usize) -> Option<String> {
    (!text.contains("#string") && !text.starts_with("#!")).then(|| {
        text.lines()
            .enumerate()
            .map(|(at, line)| format!("{:1$}{2}\n", "", indent(at), line.trim_start()))
            .collect()
    })
}

/// The library's files and the bindings, but for the formatter's samples.
fn library_texts() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();

    jai_files(&root.join("stdlib"), &mut files);
    jai_files(&root.join("bindings"), &mut files);

    files
        .into_iter()
        .filter(|path| !path.components().any(|part| part.as_os_str() == "fixtures"))
        .filter_map(|path| {
            Some((
                path.display().to_string(),
                std::fs::read_to_string(path).ok()?,
            ))
        })
        .collect()
}

fn platform(os: &'static str, cpu: &'static str) -> PlatformTarget {
    PlatformTarget {
        os,
        cpu,
        architecture: "X64",
    }
}

#[test]
fn outlines_miss_nothing() {
    let files = library_texts();
    let targets = [
        platform("LINUX", "X64"),
        platform("WINDOWS", "X64"),
        platform("MACOS", "ARM64"),
        platform("WASM", "WASM"),
    ];
    let mut plain = 0;
    let mut wrong = Vec::new();

    for (path, text) in &files {
        for target in targets {
            if parse_file_for_target(FileId(0), &text.as_str().into(), target).is_err() {
                continue;
            }

            plain += usize::from(!Outline::of(text.as_bytes(), target).0.acts);

            for what in missing(text, target) {
                wrong.push(format!("{path} on {}: {what}", target.os));
            }
        }
    }

    assert!(
        wrong.is_empty(),
        "{} missing\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
    assert!(
        plain > 2 * files.len(),
        "{plain} outlines of {} files",
        files.len()
    );
}

/// An outline is read by the brackets of the text: how its lines are indented changes nothing.
#[test]
fn an_outline_does_not_depend_on_the_layout() {
    let target = platform("LINUX", "X64");

    for (path, text) in library_texts() {
        let outline = Outline::of(text.as_bytes(), target);
        let layouts: [&dyn Fn(usize) -> usize; 3] = [&|_| 0, &|_| 4, &|line| line * 7 % 11];

        for indent in layouts {
            if let Some(text) = laid_out(&text, indent) {
                assert_eq!(Outline::of(text.as_bytes(), target), outline, "{path}");
            }
        }
    }
}

/// What does something when it is loaded is found wherever it stands.
#[test]
fn effects_are_found_in_any_layout() {
    let target = platform("LINUX", "X64");
    let acts = |text: &str| Outline::of(text.as_bytes(), target).0.acts;

    for text in [
        "        #add_context a: int;",
        "f :: () { } #run f();",
        "f :: () {\n} x: int; /* } */ #insert \"\";",
        "S :: struct { a: int; } #run g();",
        "#if DEBUG {\nf :: () {\n}\n        #add_context a: int; }",
        "#if OS == .WINDOWS { } else { #add_context a: int; }",
        "#if OS == .LINUX #add_context a: int;",
        "#if DEBUG == \"a:b\" { #run f(); }",
        "X :: #string END\n{ \"\nEND\n#add_context a: int;",
        "X :: \"}\"; f :: () { \"{\"; }    #  run f();",
        "f :: ()\n#program_export\n{ }",
        "x: int = 1; f :: () #program_export { }",
        "C :: #library,link_always \"c\";",
        "C :: #library , no_dll , link_always \"c\";",
        "x: int; @Section(a)",
        "x: int /* @ */ @Section(a);",
        "#assert OS == .WINDOWS;",
        "#assert size_of(int) == 8; #run f();",
        "#assert(size_of(int) == 8, \"a;b\"); #add_context a: int;",
        "#assert size_of(int) == 8 @Section(a)",
        "f :: () -> int #modify { return true; } { return 1; } #run f();",
        "#module_parameters(A := 1) { B: int; } #run f();",
        "#module_parameters(A := 1) { #run f(); }",
        "x := ifx A { 1; } else { 2; };",
        "f :: () {",
        "}",
    ] {
        assert!(acts(text), "{text}");
    }

    for text in [
        "f :: () { #run g(); } g :: () { }",
        "f :: () { #string END\n#add_context a: int;\nEND\n}",
        "/* #run f(); */ // #run f();\nX :: \"#run f();\";",
        "#if OS == .WINDOWS {\n#add_context a: int;\n}",
        "#if OS == .LINUX { } else { #run f(); }",
        "S :: struct { x: int; #assert OS == .WINDOWS; }",
        "X :: #run f();",
        "#assert size_of(int) == 8; x: int;",
        "#assert size_of(int) == 8 \"#run f();\"; x: int;",
    ] {
        assert!(!acts(text), "{text}");
    }
}

/// The names of a file are found wherever they stand.
#[test]
fn names_are_found_in_any_layout() {
    let target = platform("LINUX", "X64");
    let text = "\
        f :: () { inner :: 1; } g :: (a: int) { }\n\
                    S :: struct { member: int; } T :: enum { TAG; } U :: #string END\ntext :: 1;\nEND\n\
        operator + :: (a: S, b: S) -> S { return a; } operator [] :: (a: S, i: int) -> int { return 1; }\n\
        DEBUG :: false; OTHER :: !DEBUG; #if DEBUG { h :: () { } } else #if OTHER { i, j: int; } else { k := .{ 1 }; } #if DEBUG l, m: int;\n\
        n: struct { x: int; } = ---; o :: ifx A then 1 else 2; #if OS == .LINUX p :: 1; else q :: 2;\n\
        r :: #import \"R\"; using s :: #import \"S\"; #module_parameters(t := 1)(u := 2) { v: int; }\n\
        w :: () -> bool #modify { return true; } { return true; } x :: inline w; y :: 1;";
    let (outline, names) = Outline::of(text.as_bytes(), target);
    let may = |name: &str| names.may_declare(name_key(name));

    assert!(!outline.acts && !names.open);

    for name in [
        "f",
        "g",
        "S",
        "T",
        "U",
        "operator+",
        "operator[]",
        "h",
        "i",
        "j",
        "k",
        "l",
        "m",
        "n",
        "o",
        "p",
        "r",
        "s",
        "t",
        "u",
        "v",
        "w",
        "x",
        "y",
    ] {
        assert!(may(name), "{name}");
    }

    for name in ["inner", "a", "member", "TAG", "text", "q"] {
        assert!(!may(name), "{name}");
    }

    let reexported: Vec<_> = outline
        .imports
        .iter()
        .map(|i| (&*i.path, i.reexported))
        .collect();

    assert_eq!(reexported, [("R", false), ("S", true)]);
}
