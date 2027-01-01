//! Every procedure with a body that the files of some folders declare, read from the parsed
//! files without compiling them. `jaic -procedures DIRS` prints them for `jacket test
//! --coverage`, which counts the ones no program was built with as code that never ran.
//!
//! The files are the `.jai` files below each folder, without hidden folders and folders named
//! `tests`. A top-level or nested `#if` on `OS` or `CPU` keeps only the branch that holds for the
//! target; a condition of any other kind keeps both branches. A file that other files `#load` or
//! `#import` (a module found in the module folders) only inside a branch the target drops is not
//! part of the program for the target, so its procedures are left out too, as are the files only
//! such files load or import.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::ast::{self, BinOp, ExprKind, StmtKind, UnOp};
use crate::parser::parse_file_ide;
use crate::source::FileId;
use crate::target::{TargetCpu, TargetOs};

/// One procedure with a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Procedure {
    pub file: PathBuf,
    pub name: String,
    /// The line it is declared on and the line its body ends on.
    pub line: u32,
    pub end: u32,
    /// The lines of the statements in the body (the declaration's too), without those of
    /// the procedures declared inside it. They are what a call of the procedure would run.
    pub lines: Vec<u32>,
    /// Whether it carries the note `@test` or `@bench`.
    pub test: bool,
}

/// The names `OS` and `CPU` have for the target in `#if` conditions.
struct Target {
    os: &'static str,
    cpu: &'static str,
}

impl Target {
    fn new(os: TargetOs, cpu: TargetCpu) -> Target {
        Target {
            os: match os {
                TargetOs::Windows => "WINDOWS",
                TargetOs::Linux => "LINUX",
                TargetOs::MacOS => "MACOS",
                TargetOs::IOS => "IOS",
                TargetOs::Wasm => "WASM",
                TargetOs::Android => "ANDROID",
                TargetOs::None => "NONE",
            },
            cpu: match cpu {
                TargetCpu::X64 => "X64",
                TargetCpu::Arm64 => "ARM64",
                TargetCpu::X86
                | TargetCpu::S390x
                | TargetCpu::PowerPc64
                | TargetCpu::Arm
                | TargetCpu::Avr
                | TargetCpu::Wasm => "CUSTOM",
            },
        }
    }

    /// Whether `cond` is true for the target, or `None` when it asks about anything else.
    fn holds(&self, cond: &ast::Expr) -> Option<bool> {
        match &cond.kind {
            ExprKind::Bool(value) => Some(*value),
            ExprKind::Unary(UnOp::Not, inner) => self.holds(inner).map(|b| !b),
            ExprKind::Binary(op @ (BinOp::And | BinOp::Or), left, right) => {
                let (left, right) = (self.holds(left), self.holds(right));
                // The value that decides the result alone: false for `&&`, true for `||`.
                let decides = *op == BinOp::Or;

                if left == Some(decides) || right == Some(decides) {
                    Some(decides)
                } else {
                    left.zip(right).map(|_| !decides)
                }
            }
            ExprKind::Binary(op @ (BinOp::Eq | BinOp::Ne), left, right) => {
                let (ExprKind::Ident(name, _), ExprKind::InferredMember(member)) =
                    (&left.kind, &right.kind)
                else {
                    return None;
                };
                let current = match name.as_str() {
                    "OS" => self.os,
                    "CPU" => self.cpu,
                    _ => return None,
                };

                Some((member.name.as_str() == current) == (*op == BinOp::Eq))
            }
            _ => None,
        }
    }
}

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();

    paths.sort();

    for path in paths {
        if crate::paths::is_hidden(&path) {
            continue;
        }

        if path.is_dir() {
            if path.file_name().is_none_or(|n| n != "tests") {
                jai_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "jai") {
            out.push(path);
        }
    }
}

/// The procedures of every file below `dirs`, in file order, for the target. `modules` are the
/// folders an `#import "Name"` looks in (`Name.jai` or `Name/module.jai`).
pub fn library_procedures(
    dirs: &[PathBuf],
    modules: &[PathBuf],
    os: TargetOs,
    cpu: TargetCpu,
) -> Vec<Procedure> {
    let target = Target::new(os, cpu);
    let mut files = Vec::new();

    for dir in dirs {
        jai_files(dir, &mut files);
    }

    let mut read = Vec::new();

    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let file = crate::paths::canonicalize(&file).unwrap_or(file);
        let parsed = parse_file_ide(FileId(0), &text);

        read.push((file, text, parsed));
    }

    // What each file loads or imports, and whether the target keeps the `#load` or `#import`.
    let mut loads: Vec<(usize, PathBuf, bool)> = Vec::new();

    for (index, (file, _, parsed)) in read.iter().enumerate() {
        let folder = file.parent().unwrap_or(Path::new(""));

        collect_loads(&parsed.file.stmts, &target, true, &mut |edge, kept| {
            let loaded = match edge {
                Edge::Load(path) => folder.join(path),
                Edge::Import(name) => match module_file(modules, name) {
                    Some(found) => found,
                    None => return,
                },
            };

            loads.push((
                index,
                crate::paths::canonicalize(&loaded).unwrap_or(loaded),
                kept,
            ));
        });
    }

    let mut dropped: Vec<bool> = vec![false; read.len()];

    loop {
        let kept: Vec<&PathBuf> = loads
            .iter()
            .filter(|(from, _, kept)| *kept && !dropped[*from])
            .map(|(_, path, _)| path)
            .collect();
        let mut changed = false;

        for (index, (file, ..)) in read.iter().enumerate() {
            let loaded = loads.iter().any(|(_, path, _)| path == file);

            if loaded && !dropped[index] && !kept.contains(&file) {
                dropped[index] = true;
                changed = true;
            }
        }

        if !changed {
            break;
        }
    }

    let mut out = Vec::new();

    for (index, (file, text, parsed)) in read.iter().enumerate() {
        if dropped[index] {
            continue;
        }

        let lines = Lines::new(text);

        Walk {
            target: &target,
            lines: &lines,
            file,
            out: &mut out,
        }
        .statements(&parsed.file.stmts);
    }

    out
}

/// Whether `note` is `@test` or `@bench`, with or without arguments.
fn is_test_note(note: &ast::Note) -> bool {
    matches!(
        note.text.split('(').next().unwrap_or_default().trim(),
        "test" | "bench"
    )
}

/// The `@test` and `@bench` procedures written beside the code in the files below `dirs` (the
/// files of folders named `tests` are test files as a whole), for the target. Coverage leaves their
/// lines out of the code it reports.
pub fn test_procedures(dirs: &[PathBuf], os: TargetOs, cpu: TargetCpu) -> Vec<Procedure> {
    let target = Target::new(os, cpu);
    let mut files = Vec::new();

    for dir in dirs {
        jai_files(dir, &mut files);
    }

    let mut out = Vec::new();

    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };

        if !text.contains("@test") && !text.contains("@bench") {
            continue;
        }

        let file = crate::paths::canonicalize(&file).unwrap_or(file);
        let parsed = parse_file_ide(FileId(0), &text);
        let lines = Lines::new(&text);

        Walk {
            target: &target,
            lines: &lines,
            file: &file,
            out: &mut out,
        }
        .statements(&parsed.file.stmts);
    }

    out.retain(|p| p.test);
    out
}

/// How a file reaches another: by `#load "file.jai"` or by `#import "Module"`.
enum Edge<'a> {
    Load(&'a str),
    Import(&'a str),
}

/// The file the module `name` is: `Name.jai` or `Name/module.jai` of the first folder that has one.
fn module_file(modules: &[PathBuf], name: &str) -> Option<PathBuf> {
    modules.iter().find_map(|folder| {
        [
            folder.join(format!("{name}.jai")),
            folder.join(name).join("module.jai"),
        ]
        .into_iter()
        .find(|file| file.is_file())
    })
}

/// The `#load`s and `#import`s among `stmts` of a file, with whether the target keeps each one:
/// not when it is in a branch the target drops.
fn collect_loads(
    stmts: &[ast::Stmt],
    target: &Target,
    kept: bool,
    found: &mut impl FnMut(Edge, bool),
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Load {
                path, ..
            } => found(Edge::Load(path), kept),
            StmtKind::Import(import) => {
                if let ast::ImportSource::Module(name) = &import.source {
                    found(Edge::Import(name), kept);
                }
            }
            StmtKind::StaticIf(branches) => {
                let (then, other) = match target.holds(&branches.cond) {
                    Some(true) => (kept, false),
                    Some(false) => (false, kept),
                    None => (kept, kept),
                };

                collect_loads(&branches.then_branch, target, then, found);
                collect_loads(&branches.else_branch, target, other, found);
            }
            _ => {}
        }
    }
}

/// The line of each byte offset of a file.
struct Lines(Vec<u32>);

impl Lines {
    fn new(text: &str) -> Lines {
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| (i + 1) as u32))
            .collect();
        Lines(starts)
    }

    /// The 1-based line `offset` is on.
    fn of(&self, offset: u32) -> u32 {
        self.0.partition_point(|&start| start <= offset) as u32
    }
}

struct Walk<'a> {
    target: &'a Target,
    lines: &'a Lines,
    file: &'a Path,
    out: &'a mut Vec<Procedure>,
}

impl Walk<'_> {
    /// The statements of a file, a struct or a body: the procedures declared in them.
    fn statements(&mut self, stmts: &[ast::Stmt]) {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::StaticIf(branches) => match self.target.holds(&branches.cond) {
                    Some(true) => self.statements(&branches.then_branch),
                    Some(false) => self.statements(&branches.else_branch),
                    None => {
                        self.statements(&branches.then_branch);
                        self.statements(&branches.else_branch);
                    }
                },
                StmtKind::Decl(decl) => self.declaration(decl, stmt.span.start),
                other => self.nested(other),
            }
        }
    }

    /// The procedures declared inside a statement that is not itself a declaration.
    fn nested(&mut self, kind: &StmtKind) {
        let mut bodies: Vec<&ast::Stmt> = Vec::new();

        match kind {
            StmtKind::Block(block) => return self.statements(&block.stmts),
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                bodies.push(then_branch);
                bodies.extend(else_branch.as_deref());
            }
            StmtKind::Switch(switch) | StmtKind::StaticSwitch(switch) => {
                for case in &switch.cases {
                    self.statements(&case.body);
                }
            }
            StmtKind::While(w) => bodies.push(&w.body),
            StmtKind::For(f) => bodies.push(&f.body),
            StmtKind::Defer {
                body, ..
            } => bodies.push(body),
            StmtKind::PushContext(push) => bodies.push(&push.body),
            _ => {}
        }

        for body in bodies {
            self.statements(std::slice::from_ref(body));
        }
    }

    fn declaration(&mut self, decl: &ast::Decl, start: u32) {
        match decl.value.get().map(|v| &v.kind) {
            Some(ExprKind::Proc(lit)) => {
                let Some(body) = lit.body() else {
                    return;
                };
                let Some(name) = decl.names.first() else {
                    return;
                };
                let mut lines = vec![self.lines.of(start)];

                self.body_lines(&body.stmts, &mut lines);
                lines.sort_unstable();
                lines.dedup();
                self.out.push(Procedure {
                    file: self.file.to_path_buf(),
                    name: name.name.as_str().to_string(),
                    line: self.lines.of(start),
                    end: self.lines.of(body.span.end.saturating_sub(1)),
                    lines,
                    test: decl.notes.iter().chain(&lit.header.notes).any(is_test_note),
                });
                self.statements(&body.stmts);
            }
            Some(ExprKind::Struct(lit)) => self.statements(&lit.body),
            _ => {}
        }
    }

    /// The lines of the statements in `stmts` that run, not those of nested procedures.
    fn body_lines(&self, stmts: &[ast::Stmt], out: &mut Vec<u32>) {
        for stmt in stmts {
            let line = self.lines.of(stmt.span.start);

            match &stmt.kind {
                StmtKind::Decl(decl) => {
                    if decl.kind != ast::DeclKind::Const {
                        out.push(line);
                    }
                }
                StmtKind::Empty | StmtKind::Scope(_) | StmtKind::Placeholder(_) => {}
                StmtKind::Block(block) => self.body_lines(&block.stmts, out),
                StmtKind::StaticIf(branches) => match self.target.holds(&branches.cond) {
                    Some(true) => self.body_lines(&branches.then_branch, out),
                    Some(false) => self.body_lines(&branches.else_branch, out),
                    None => {
                        self.body_lines(&branches.then_branch, out);
                        self.body_lines(&branches.else_branch, out);
                    }
                },
                StmtKind::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    out.push(line);
                    self.body_lines(std::slice::from_ref(then_branch), out);

                    if let Some(other) = else_branch {
                        self.body_lines(std::slice::from_ref(other), out);
                    }
                }
                StmtKind::Switch(switch) => {
                    out.push(line);

                    for case in &switch.cases {
                        self.body_lines(&case.body, out);
                    }
                }
                StmtKind::StaticSwitch(switch) => {
                    for case in &switch.cases {
                        self.body_lines(&case.body, out);
                    }
                }
                StmtKind::While(w) => {
                    out.push(line);
                    self.body_lines(std::slice::from_ref(&w.body), out);
                }
                StmtKind::For(f) => {
                    out.push(line);
                    self.body_lines(std::slice::from_ref(&f.body), out);
                }
                StmtKind::Defer {
                    body, ..
                } => self.body_lines(std::slice::from_ref(body), out),
                StmtKind::PushContext(push) => {
                    out.push(line);
                    self.body_lines(std::slice::from_ref(&push.body), out);
                }
                _ => out.push(line),
            }
        }
    }
}

/// The procedures as records, one per line: `procedure`, file, name, first line, last line and
/// the lines that run (comma-separated), separated by tabs.
pub fn records(procedures: &[Procedure]) -> String {
    let mut text = String::new();

    for p in procedures {
        let lines: Vec<String> = p.lines.iter().map(u32::to_string).collect();
        let _ = writeln!(
            text,
            "procedure\t{}\t{}\t{}\t{}\t{}",
            p.file.display(),
            p.name,
            p.line,
            p.end,
            lines.join(",")
        );
    }

    text
}

/// The `@test` and `@bench` procedures as records, one per line: `test`, file, name, first line and
/// last line, separated by tabs.
pub fn test_records(procedures: &[Procedure]) -> String {
    let mut text = String::new();

    for p in procedures {
        let _ = writeln!(
            text,
            "test\t{}\t{}\t{}\t{}",
            p.file.display(),
            p.name,
            p.line,
            p.end
        );
    }

    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str, os: TargetOs) -> Vec<Procedure> {
        let dir = std::env::temp_dir().join(format!(
            "jaic-procedures-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("tests")).unwrap();
        std::fs::write(dir.join("a.jai"), source).unwrap();
        std::fs::write(dir.join("tests/skipped.jai"), "t :: () { x := 1; }\n").unwrap();
        let found = library_procedures(std::slice::from_ref(&dir), &[], os, TargetCpu::X64);
        let _ = std::fs::remove_dir_all(&dir);

        found
    }

    #[test]
    fn procedures_have_their_name_span_and_running_lines() {
        let found = read(
            "add :: (a: int, b: int) -> int {\n    c := a + b;\n    // note\n    return c;\n}\n\nforeign_one :: (x: int) #foreign lib;\n",
            TargetOs::Linux,
        );

        assert_eq!(found.len(), 1, "{found:?}");
        let add = &found[0];

        assert_eq!((add.name.as_str(), add.line, add.end), ("add", 1, 5));
        assert_eq!(add.lines, [1, 2, 4]);
        assert!(add.file.ends_with("a.jai"));
    }

    #[test]
    fn nested_procedures_are_separate_and_not_part_of_the_outer_lines() {
        let found = read(
            "outer :: () {\n    inner :: () {\n        y := 2;\n    }\n    x := 1;\n}\nS :: struct {\n    method :: (s: S) { z := 3; }\n}\n",
            TargetOs::Linux,
        );
        let names: Vec<_> = found.iter().map(|p| p.name.as_str()).collect();

        assert_eq!(names, ["outer", "inner", "method"]);
        assert_eq!(found[0].lines, [1, 5]);
        assert_eq!(found[1].lines, [2, 3]);
    }

    #[test]
    fn an_if_on_os_keeps_the_branch_of_the_target() {
        let source = "#if OS == .WINDOWS {\n    win :: () { a := 1; }\n} else {\n    other :: () { a := 1; }\n}\n#if OS == .WINDOWS || OS == .LINUX {\n    both :: () { a := 1; }\n}\n#if SOMETHING {\n    maybe :: () { a := 1; }\n}\n";
        let linux: Vec<_> = read(source, TargetOs::Linux)
            .into_iter()
            .map(|p| p.name)
            .collect();

        assert_eq!(linux, ["other", "both", "maybe"]);
        let windows: Vec<_> = read(source, TargetOs::Windows)
            .into_iter()
            .map(|p| p.name)
            .collect();

        assert_eq!(windows, ["win", "both", "maybe"]);
    }

    #[test]
    fn a_file_loaded_only_where_the_target_drops_is_left_out() {
        let dir =
            std::env::temp_dir().join(format!("jaic-procedures-loads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("module.jai"),
            "#load \"shared.jai\";\n#if OS == .WINDOWS {\n    #load \"windows.jai\";\n} else {\n    #load \"unix.jai\";\n}\n",
        )
        .unwrap();
        std::fs::write(dir.join("shared.jai"), "common :: () { a := 1; }\n").unwrap();
        std::fs::write(
            dir.join("windows.jai"),
            "#load \"windows_more.jai\";\nonly_windows :: () { a := 1; }\n",
        )
        .unwrap();
        std::fs::write(dir.join("windows_more.jai"), "deeper :: () { a := 1; }\n").unwrap();
        std::fs::write(dir.join("unix.jai"), "only_unix :: () { a := 1; }\n").unwrap();
        let names = |os| {
            library_procedures(std::slice::from_ref(&dir), &[], os, TargetCpu::X64)
                .into_iter()
                .map(|p| p.name)
                .collect::<Vec<_>>()
        };
        let (linux, windows) = (names(TargetOs::Linux), names(TargetOs::Windows));
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(linux, ["common", "only_unix"]);
        assert_eq!(windows, ["common", "only_windows", "deeper"]);
    }

    #[test]
    fn a_module_imported_only_where_the_target_drops_is_left_out() {
        let dir =
            std::env::temp_dir().join(format!("jaic-procedures-imports-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("native")).unwrap();
        std::fs::write(
            dir.join("module.jai"),
            "#if OS == .WINDOWS {\n    #load \"windows.jai\";\n} else {\n    #load \"unix.jai\";\n}\nShared :: #import \"native/both\";\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("windows.jai"),
            "Native :: #import \"native/windows\";\nBoth :: #import \"native/both\";\nwin :: () { a := 1; }\n",
        )
        .unwrap();
        std::fs::write(dir.join("unix.jai"), "unix :: () { a := 1; }\n").unwrap();
        std::fs::write(
            dir.join("native/windows.jai"),
            "#load \"windows_extra.jai\";\nnative_windows :: () { a := 1; }\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("native/windows_extra.jai"),
            "extra :: () { a := 1; }\n",
        )
        .unwrap();
        std::fs::write(dir.join("native/both.jai"), "both :: () { a := 1; }\n").unwrap();
        let names = |os| {
            let mut names = library_procedures(
                std::slice::from_ref(&dir),
                std::slice::from_ref(&dir),
                os,
                TargetCpu::X64,
            )
            .into_iter()
            .map(|p| p.name)
            .collect::<Vec<_>>();

            names.sort();
            names
        };
        let (linux, windows) = (names(TargetOs::Linux), names(TargetOs::Windows));
        let _ = std::fs::remove_dir_all(&dir);

        // `native/both` is imported by a kept file for each target, `native/windows` and what it loads only by `windows.jai`.
        assert_eq!(linux, ["both", "unix"]);
        assert_eq!(windows, ["both", "extra", "native_windows", "win"]);
    }

    #[test]
    fn records_are_tab_separated() {
        let p = Procedure {
            file: PathBuf::from("/m/a.jai"),
            name: "f".into(),
            line: 3,
            end: 9,
            lines: vec![3, 4, 8],
            test: false,
        };

        assert_eq!(records(&[p]), "procedure\t/m/a.jai\tf\t3\t9\t3,4,8\n");
    }

    #[test]
    fn test_procedures_are_found_beside_the_code() {
        let dir =
            std::env::temp_dir().join(format!("jaic-procedures-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("tests")).unwrap();
        std::fs::write(
            dir.join("a.jai"),
            "add :: (a: int, b: int) -> int {\n    return a + b;\n}\n\nadds :: () {\n    x := add(1, 2);\n} @test\n\nspeed :: () {\n    y := add(3, 4);\n} @bench\n\nnamed :: () {\n    z := 1;\n} @test(\"n\")\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("tests/b.jai"),
            "checks :: () {\n    x := 1;\n} @test\n",
        )
        .unwrap();
        let found = test_procedures(std::slice::from_ref(&dir), TargetOs::Linux, TargetCpu::X64);
        let _ = std::fs::remove_dir_all(&dir);
        let mut ranges: Vec<_> = found
            .iter()
            .map(|p| (p.name.as_str(), p.line, p.end))
            .collect();

        ranges.sort_unstable();
        assert_eq!(
            ranges,
            [("adds", 5, 7), ("named", 13, 15), ("speed", 9, 11)]
        );
        assert_eq!(
            test_records(&found[..1]),
            format!(
                "test\t{}\t{}\t{}\t{}\n",
                found[0].file.display(),
                found[0].name,
                found[0].line,
                found[0].end
            )
        );
    }
}
