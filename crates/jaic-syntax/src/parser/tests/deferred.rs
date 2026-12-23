//! Procedure bodies and constant values parsed on first use (`parse_file_for_target`).
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::{
    PlatformTarget, parse_decl_range, parse_decl_range_in, parse_file_for_target,
    parse_library_file, same_ranges,
};
use crate::ast::{Decl, ExprKind, ProcLit, StmtKind};
use crate::source::FileId;

const TARGET: PlatformTarget = PlatformTarget {
    os: "LINUX",
    cpu: "X64",
    architecture: "X64",
};

fn procs(file: &crate::ast::File) -> Vec<Arc<ProcLit>> {
    file.stmts
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Decl(decl) => match decl.value.get().map(|v| &v.kind) {
                Some(ExprKind::Proc(lit)) => Some(lit.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn a_body_is_parsed_when_first_read() {
    let src = "used :: () -> int { return 1 + 2; }\nunused :: () { this is not ( parsed }\n";
    let file = parse_file_for_target(FileId(3), &src.into(), TARGET).expect("parses");
    let [used, unused] = procs(&file).try_into().unwrap();

    assert!(used.body_pending() && unused.body_pending());
    assert_eq!(
        unused.body_span().map(|s| (s.start, s.end)),
        Some((
            src.find("{ this").unwrap() as u32,
            src.rfind('}').unwrap() as u32 + 1
        ))
    );
    assert_eq!(used.body().unwrap().stmts.len(), 1);
    assert!(!used.body_pending());
    assert!(unused.body_pending());
    assert_eq!(used.body().unwrap().span.file, FileId(3));
    assert!(used.body_findings().error.is_none());
}

#[test]
fn a_syntax_error_in_a_deferred_body_is_found_when_it_is_read() {
    let src = "f :: () { x := ; }";
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("header parses");
    let [lit] = procs(&file).try_into().unwrap();

    assert!(lit.body().unwrap().stmts.is_empty());
    assert!(lit.body_findings().error.is_some());
    assert!(super::super::parse_file(FileId(0), src).is_err());
}

#[test]
fn a_body_that_imports_is_parsed_with_its_file() {
    let src = "f :: () { #import \"Basic\"; g :: () { h(); } }";
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("parses");
    let [lit] = procs(&file).try_into().unwrap();

    assert!(!lit.body_pending());
}

#[test]
fn a_relocated_deferred_body_names_the_new_file() {
    let src = "f :: () { g(); }";
    let placeholder = crate::ast::relocate::PLACEHOLDER_FILE;
    let mut file = parse_file_for_target(placeholder, &src.into(), TARGET).expect("parses");

    crate::ast::relocate::relocate(&mut file, FileId(7));
    let [lit] = procs(&file).try_into().unwrap();

    assert!(lit.body_pending());
    assert_eq!(lit.body_span().unwrap().file, FileId(7));
    assert_eq!(lit.body().unwrap().stmts[0].span.file, FileId(7));
}

fn decls(file: &crate::ast::File) -> Vec<Arc<Decl>> {
    let mut out = Vec::new();

    for stmt in &file.stmts {
        match &stmt.kind {
            StmtKind::Decl(decl) => out.push(decl.clone()),
            StmtKind::StaticIf(branch) => {
                for stmt in &branch.then_branch {
                    if let StmtKind::Decl(decl) = &stmt.kind {
                        out.push(decl.clone());
                    }
                }
            }
            _ => {}
        }
    }

    out
}

#[test]
fn a_constant_value_is_parsed_when_first_read() {
    let src = "N :: 1 + 2;
f :: (x: s32) -> s32 #c_call #foreign libc;
E :: enum u8 { A; B :: 4; }
#if OS == .LINUX { M :: N * 2; }
unused :: this is not [ parsed ];
";
    let file = parse_file_for_target(FileId(3), &src.into(), TARGET).expect("parses");
    let decls = decls(&file);
    let [n, f, e, m, unused] = decls.as_slice() else {
        panic!("{} declarations", decls.len());
    };

    let parsed: Vec<_> = decls
        .iter()
        .filter(|d| !d.value.is_pending())
        .map(|d| d.names[0].name.as_str())
        .collect();

    assert!(parsed.is_empty(), "{parsed:?} parsed with the file");
    assert_eq!(
        unused.value.span().map(|s| (s.start, s.end)),
        Some((
            src.find("this").unwrap() as u32,
            src.rfind(';').unwrap() as u32
        ))
    );
    assert!(matches!(
        n.value.get().map(|v| &v.kind),
        Some(ExprKind::Binary(..))
    ));
    assert!(!n.value.is_pending());
    assert!(matches!(
        f.value.get().map(|v| &v.kind),
        Some(ExprKind::Proc(_))
    ));
    assert!(matches!(
        e.value.get().map(|v| &v.kind),
        Some(ExprKind::Enum(_))
    ));
    assert_eq!(m.value.get().unwrap().span.file, FileId(3));
    assert!(unused.value.is_pending());
    assert!(n.value.findings().error.is_none());
}

#[test]
fn a_struct_with_several_modify_blocks_is_not_cut_after_the_first() {
    let src = "S :: struct(N: int)\n#modify { N += 1; }\n#modify { N *= 2; }\n{ x: int; }\n";
    let text: Arc<str> = src.into();
    let full = parse_library_file(FileId(1), &text, TARGET, false).unwrap();
    let lazy = parse_library_file(FileId(1), &text, TARGET, true).unwrap();

    assert_eq!(lazy.stmts.len(), full.stmts.len());
}

#[test]
fn a_modify_block_on_the_line_after_a_struct_stays_with_it() {
    let src = "S :: struct(N: int) { x: int; }\n#modify { N += 1; }\nT :: 2;\n";
    let text: Arc<str> = src.into();
    let full = parse_library_file(FileId(1), &text, TARGET, false).unwrap();
    let lazy = parse_library_file(FileId(1), &text, TARGET, true).unwrap();

    assert_eq!(lazy.stmts.len(), full.stmts.len());
}

#[test]
fn a_syntax_error_in_a_deferred_value_is_found_when_it_is_read() {
    let src = "N :: 1 + ;";
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("declaration parses");
    let [decl] = decls(&file).try_into().unwrap();

    assert!(decl.value.is_some());
    assert!(decl.value.get().is_none());
    assert!(decl.value.findings().error.is_some());
    assert!(super::super::parse_file(FileId(0), src).is_err());
}

#[test]
fn a_variables_initializer_is_parsed_when_first_read() {
    // Longer than the tokens the parser has made when it meets one, so its end is found in the
    // text.
    let table = "0, ".repeat(24);
    let src = format!(
        "a := 1 + 2;
b: int = 3;
c: [] u32 = u32.[{table}];
d := .{{ x = .{{ {table} }}, y = \";}}\" }};
#if OS == .LINUX {{ e := .[ .{{ {table} }}, 7 ]; f := 5; }}
g : int : 4;
h := (s32) -> s32;
unused: int = this is not [ parsed ];
last := 1;
"
    );
    let text: Arc<str> = src.as_str().into();
    let file = parse_file_for_target(FileId(3), &text, TARGET).expect("parses");
    let all = decls(&file);
    let names: Vec<_> = all.iter().map(|d| d.names[0].name.as_str()).collect();

    assert_eq!(
        names,
        ["a", "b", "c", "d", "e", "f", "g", "h", "unused", "last"]
    );

    for decl in &all {
        let name = decl.names[0].name;

        assert!(decl.value.is_pending(), "`{name}` is parsed with the file");
        assert_eq!(
            src.as_bytes()[decl.value.span().unwrap().end as usize],
            b';'
        );
    }

    assert!(all[8].value.findings().error.is_some());
    assert!(all[7].value.findings().lenient.is_empty());

    let sound = src.replace("this is not [ parsed ]", "0").into();
    let full = parse_library_file(FileId(1), &sound, TARGET, false).expect("parses");
    let lazy = parse_library_file(FileId(1), &sound, TARGET, true).expect("parses");

    assert_eq!(full.lenient, lazy.lenient);
    assert!(shape(&full) == shape(&lazy), "the same tree either way");
}

#[test]
fn a_syntax_error_in_a_deferred_initializer_is_the_one_a_full_parse_gives() {
    let table = "1, ".repeat(100);

    for src in [
        "a := 1 + ;\n".to_string(),
        "a: int = 1 2;\n".to_string(),
        "a: [] int = int.[1, 2 3];\n".to_string(),
        format!("a := int.[{table}, 4];\n"),
        format!("a := int.[{table} \"\\q\"];\n"),
        "a: int = ;\n".to_string(),
        format!("a := int.[{table};\nb := 1;\n"),
        format!("a := int.[{table} \"];\nb := 1;\n"),
        format!("a := int.[{table}"),
    ] {
        let text: Arc<str> = src.as_str().into();
        let full = parse_library_file(FileId(0), &text, TARGET, false).unwrap_err();
        let lazy = match parse_library_file(FileId(0), &text, TARGET, true) {
            Ok(file) => decls(&file)
                .iter()
                .find_map(|decl| decl.value.findings().error.cloned())
                .unwrap_or_else(|| panic!("{src:?} parsed")),
            Err(error) => error,
        };

        assert_eq!(
            (&lazy.message, lazy.code, lazy.span),
            (&full.message, full.code, full.span),
            "{src:?}"
        );
    }
}

/// Checks that `src` reads the same whole and with its parts left for later: how many tokens
/// each reading made and looked at.
fn tokens_read(src: &str) -> (u64, u64) {
    let text: Arc<str> = src.into();
    let (full, all) = crate::work::measure(|| parse_library_file(FileId(1), &text, TARGET, false));
    let full = full.unwrap_or_else(|e| panic!("{src:?}: {}", e.message));
    let (lazy, some) = crate::work::measure(|| parse_library_file(FileId(1), &text, TARGET, true));
    let lazy = lazy.unwrap_or_else(|e| panic!("{src:?}: {}", e.message));

    assert_eq!(full.lenient, lazy.lenient, "{src:?}");
    assert!(shape(&full) == shape(&lazy), "{src:?}\n{full:?}\n{lazy:?}");

    (all, some)
}

/// Statements that are not a plain `NAME :: value;` or a layout check, but look like one at the
/// start, read as a full parse reads them.
#[test]
fn a_statement_that_only_looks_plain_is_read_as_a_full_parse_reads_it() {
    for src in [
        "A :: 1; B :: 2; // both\nC :: 3 /* ; */ ;",
        "A :: 1; @note\nB :: 2;",
        "A :: 1; @note B :: 2;",
        "A :: 1 @note\n;\nB :: 2;",
        "A\\_B :: 1;\nC :: A\\_B;",
        "\u{a0}A\u{a0}:: 1;\nµs :: 2;",
        "A\n::\n1\n;",
        "A, B :: 1, 2;",
        "A : int : 1;",
        "operator + :: (a: V, b: V) -> V { return a; }",
        "operator == :: eq;",
        "using E :: enum { A; };\nF :: enum { B; };\nG :: enum { C; }\nH :: 1;",
        "S :: struct { x: int; } ;\nT :: 1;",
        "S :: struct { x: int; } @note\nT :: 1;",
        "S :: struct { x: int; } #no_padding\nT :: 1;",
        "S :: struct(N: int) { x: [N] int; }\n#modify { return true; }\nT :: 1;",
        "f :: () { A :: 1; B :: 2; #assert(size_of(S) == 8); }",
        "f :: () #foreign lib;\ng :: () -> s32 #c_call #foreign lib \"h\";",
        "l :: #library \"c\";\nm :: #import \"M\";\ne :: () #program_export { }",
        "#if OS == .LINUX { A :: 1; #assert(size_of(S) == 8); } else { A :: 2; }\nB :: 1;",
        "#if OS == .MACOS { A :: 1; } else { B :: 2; }\nC :: 1;",
        "#if DEBUG { A :: 1; #assert(size_of(S) == 8); }\nB :: 1;",
        "#if DEBUG { #if OS == .LINUX { A :: 1; } }\nB :: 1;",
        "S :: struct { A :: 1; #if N { B :: 2; } #assert(size_of(T) == 8); } A :: 1;",
        "H :: #string END\nA :: 1;\nEND\nB :: 1;",
        "V :: .{ a = \";\", b = .[1, 2] };\nW :: #run f(1, 2);\nX :: #run { return 1; };\nY :: 1;",
        "V :: ifx A then 1 else 2;\nW :: (a: int) => a + 1;\nX :: 1;",
        "x := 1;\nA :: x;\ny: int;\nB :: y;",
        "V :: Vector4.{ 1, 2, 3, 4 };\nW :: v2.[1, 2];\nX :: 0x1.{ };\nY :: a.b1.{ 1. };",
        "f();\nA :: 1;",
        "#run f();\nA :: 1;\n#scope_file\nB :: 1;\n#load \"b.jai\";\nC :: 1;",
    ] {
        tokens_read(src);
    }
}

#[test]
fn a_layout_check_is_read_as_a_full_parse_reads_it() {
    for (src, plain) in [
        ("#assert(size_of(T) == 8);", true),
        ("#assert(align_of(T) == 8);", true),
        ("#assert(offset_of(T, \"a\") == 8);", true),
        ("#assert(offset_of(T.a) == 8);", true),
        ("#assert(size_of(T)==008);", true),
        ("#assert(size_of(T )  ==\t8 ) ;", true),
        ("#assert(offset_of(T,\"a\" ) == 999999999999999999 );", true),
        ("#assert( size_of(T) == 8);", false),
        ("#assert(size_of(T) == 8) \"message\";", false),
        ("#assert(size_of(T) == 8, \"message\");", false),
        ("#assert(size_of(T) == 8) && A;", false),
        ("#assert(size_of(T) == 0x8);", false),
        ("#assert(size_of(T) == 8 + A);", false),
        ("#assert(size_of(T) != 8);", false),
        ("#assert(size_of(*T) == 8);", false),
        ("#assert(size_of(M.T.a) == 8);", false),
        ("#assert(offset_of(T, \"a b\") == 8);", false),
        ("#assert(OS == .LINUX);", false),
        ("#assert size_of(T) == 8;", false),
        ("#assert,stallable(size_of(T) == 8);", false),
        ("#assert(\n    size_of(T) == 8\n);", false),
    ] {
        tokens_read(src);
        tokens_read(&format!("A :: 1;\n{src} @note\nB :: 2;"));

        let file = parse_file_for_target(FileId(0), &src.into(), TARGET).unwrap();
        let StmtKind::Assert(assert) = &file.stmts[0].kind else {
            panic!("{src}");
        };

        assert_eq!(assert.cond.is_pending(), plain, "{src}");

        let measured = assert.cond.measured_type();

        assert_eq!(assert.cond.is_pending(), plain, "{src}");

        assert!(matches!(
            assert.cond.kind,
            ExprKind::Binary(..) | ExprKind::Call { .. }
        ));

        assert_eq!(assert.cond.measured_type(), measured, "{src}");
        assert!(!plain || measured.is_some(), "{src}");
    }
}

/// A name no declaration may take is refused in a plain constant as in any other.
#[test]
fn a_plain_constant_cannot_take_a_reserved_name() {
    for name in [
        "Code", "string", "s16", "null", "then", "case", "struct", "for",
    ] {
        let text: Arc<str> = format!("A :: 1;\n{name} :: 2;\nB :: 3;\n").into();
        let full = parse_library_file(FileId(0), &text, TARGET, false).unwrap_err();
        let lazy = parse_library_file(FileId(0), &text, TARGET, true).unwrap_err();

        assert_eq!(
            (&lazy.message, lazy.code, lazy.span),
            (&full.message, full.code, full.span),
            "{name}"
        );
    }
}

/// What follows an aggregate does not change whether it is left for later.
#[test]
fn an_aggregate_is_left_for_later_whatever_statement_follows_it() {
    let theme = "Theme :: struct {\n    color := Vector4.{ .5, .5, .5, 1.0 };\n}";

    for next in [
        "",
        "\nB :: 1;",
        "\n#assert(size_of(Theme) == 16);",
        "\nb: int;",
        "\n#run f();",
    ] {
        let text: Arc<str> = format!("{theme}{next}\n").into();
        let file = parse_file_for_target(FileId(0), &text, TARGET).unwrap();
        let StmtKind::Decl(decl) = &file.stmts[0].kind else {
            panic!("not a declaration");
        };

        assert!(decl.value.is_pending(), "{next:?}");
        tokens_read(&text);
    }
}

/// A mistake in a layout check is found when the file loads: only one that parses is left for
/// later.
#[test]
fn a_syntax_error_in_a_layout_check_is_reported_with_its_file() {
    for src in [
        "#assert(size_of(T) == );",
        "#assert(size_of(T == 8);",
        "#assert(size_of(T) == 8;",
        "#assert(offset_of(T, \"a) == 8);",
        "#assert(size_of(struct) == 8);",
        "#assert(size_of(T) == 99999999999999999999999999999999999999999999);",
        "#assert(size_of(T) == 8)",
    ] {
        let text: Arc<str> = format!("A :: 1;\n{src}\nB :: 2;\n").into();
        let full = parse_library_file(FileId(0), &text, TARGET, false).unwrap_err();
        let lazy = parse_library_file(FileId(0), &text, TARGET, true).unwrap_err();

        assert_eq!(
            (&lazy.message, lazy.code, lazy.span),
            (&full.message, full.code, full.span),
            "{src:?}"
        );
    }
}

#[test]
fn a_plain_constant_or_layout_check_costs_the_parser_a_few_token_reads() {
    // The share of tokens read does not depend on how many statements there are.
    let count = if cfg!(miri) {
        10
    } else {
        100
    };
    let constants: String = (0..count)
        .map(|n| format!("NAME_{n} :: {n} + {n};\n"))
        .collect();
    let checks: String = (0..count)
        .map(|n| format!("#assert(offset_of(T, \"m{n}\") == {n});\n"))
        .collect();

    for src in [constants, checks] {
        let (all, some) = tokens_read(&src);

        assert!(some * 2 < all, "{some} tokens looked at, not {all}");
    }
}

#[test]
fn the_condition_of_a_layout_check_is_read_without_tokens() {
    let src = "#assert(offset_of(T, \"a\") == 8);";
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).unwrap();
    let StmtKind::Assert(assert) = &file.stmts[0].kind else {
        panic!("not an assert");
    };
    let (is_comparison, visits) =
        crate::work::measure(|| matches!(assert.cond.kind, ExprKind::Binary(..)));

    assert!(is_comparison);
    assert_eq!(visits, 0);
}

#[test]
fn a_relocated_layout_check_names_the_new_file() {
    let placeholder = crate::ast::relocate::PLACEHOLDER_FILE;
    let src = "#assert(size_of(T) == 8);";
    let mut file = parse_file_for_target(placeholder, &src.into(), TARGET).expect("parses");

    crate::ast::relocate::relocate(&mut file, FileId(7));

    let StmtKind::Assert(assert) = &file.stmts[0].kind else {
        panic!("not an assert");
    };

    assert!(assert.cond.is_pending());
    assert_eq!(assert.cond.written_at().file, FileId(7));
    assert_eq!(assert.cond.span.file, FileId(7));
}

/// Values that loading the file reads, that every compile reads, or whose end only a full parse
/// finds, are parsed with the file.
#[test]
fn values_read_when_the_file_loads_are_parsed_with_it() {
    let src = concat!(
        "S :: struct { x: int; }
",
        "U :: union { a: u8; b: u16; }
",
        "lib :: #library \"c\";
",
        "f :: () #program_export;
",
        "g :: () { }
",
        "using E :: enum { A; }
",
        "a, b :: 1, 2;
",
        "H :: #string END\ntext\nEND\n",
        "D :: 1 #deprecated;
",
        "Q :: 2; @note\n",
        "P :: struct { y: int; } #no_padding\n",
        "a_, b_ := f();\n",
        "c := #string END\ntext\nEND\n",
        "d := 1; @note\n",
        "e := 1 @note\n;\n",
        "g_ := (x: int) -> int { return x; };\n",
        "k := #run { return 1; };\n",
        "l: int;\n",
        "m: int #elsewhere;\n",
    );
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("parses");
    let decls = decls(&file);
    let pending: Vec<_> = decls
        .iter()
        .filter(|d| d.value.is_pending())
        .map(|d| d.names[0].name.as_str())
        .collect();

    assert_eq!(
        pending,
        ["S", "U", "g", "Q", "d"],
        "`S`, `U`, `g`, `Q` and `d` are plain; the rest are read at load or have more after the body"
    );
}

#[test]
fn a_relocated_deferred_value_names_the_new_file() {
    let src = "N :: 1 + 2;";
    let placeholder = crate::ast::relocate::PLACEHOLDER_FILE;
    let mut file = parse_file_for_target(placeholder, &src.into(), TARGET).expect("parses");

    crate::ast::relocate::relocate(&mut file, FileId(7));
    let [decl] = decls(&file).try_into().unwrap();

    assert!(decl.value.is_pending());
    assert_eq!(decl.value.span().unwrap().file, FileId(7));
    assert_eq!(decl.value.get().unwrap().span.file, FileId(7));
    assert_eq!(decl.span.file, FileId(7));
}

/// The tree printed with its `AstId`s, which count up in creation order, left out.
fn shape(file: &crate::ast::File) -> String {
    let text = format!("{file:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();

    while let Some(at) = rest.find("AstId(") {
        let after = &rest[at + "AstId(".len()..];
        let close = after.find(')').unwrap();

        out.push_str(&rest[..at]);
        out.push_str("AstId");
        rest = &after[close + 1..];
    }

    out.push_str(rest);
    out
}

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();

    entries.sort_by_key(std::fs::DirEntry::path);

    for entry in entries {
        let path = entry.path();

        if path.is_dir() {
            jai_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "jai") {
            out.push(path);
        }
    }
}

/// The constructs of `stmts` read leniently in the parts left for later, which it parses.
fn deferred_leniencies(stmts: &[crate::ast::Stmt], found: &mut Vec<crate::ast::ParsedLeniency>) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Decl(decl) => {
                found.extend(decl.value.findings().lenient);

                if let Some(ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) {
                    found.extend(lit.body_findings().lenient);
                }
            }
            StmtKind::StaticIf(branch) => {
                deferred_leniencies(&branch.then_branch, found);
                deferred_leniencies(&branch.else_branch, found);
            }
            _ => {}
        }
    }
}

/// Why `text` does not read the same for `target` with its parts parsed on first use as parsed
/// with the file: the same tree and the same lenient constructs. A text that does not parse is an error too: loading the file would not report it.
fn reads_differently(text: &Arc<str>, target: PlatformTarget) -> Option<String> {
    let mut full = match parse_library_file(FileId(1), text, target, false) {
        Ok(full) => full,
        Err(error) => return Some(format!("does not parse: {}", error.message)),
    };
    let mut deferred = match parse_library_file(FileId(1), text, target, true) {
        Ok(deferred) => deferred,
        Err(error) => return Some(format!("parses only as a whole: {}", error.message)),
    };

    let mut lenient = std::mem::take(&mut deferred.lenient);
    let mut expected = std::mem::take(&mut full.lenient);

    deferred_leniencies(&deferred.stmts, &mut lenient);
    lenient.sort_by_key(|l| (l.span.start, l.span.end));
    expected.sort_by_key(|l| (l.span.start, l.span.end));

    if expected != lenient {
        return Some("reads other lenient constructs with parts left for later".into());
    }

    (shape(&full) != shape(&deferred)).then(|| "reads differently with parts left for later".into())
}

/// Every standard library and example file reads the same with its bodies and values parsed on
/// first use as parsed with the file, for each platform.
#[test]
fn deferred_parts_of_the_standard_library_match_a_full_parse() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();

    jai_files(&root.join("stdlib"), &mut files);
    assert!(files.len() > 100, "found the standard library");
    jai_files(&root.join("examples"), &mut files);

    let targets = [
        ("LINUX", "X64", "X64"),
        ("MACOS", "ARM64", "ARM64"),
        ("WINDOWS", "X64", "X64"),
        ("WASM", "CUSTOM", "WASM32"),
    ];
    let mut wrong = Vec::new();

    for path in &files {
        let text: Arc<str> = std::fs::read_to_string(path).unwrap().into();

        for (os, cpu, architecture) in targets {
            let target = PlatformTarget {
                os,
                cpu,
                architecture,
            };

            // A tool's test input may be text that does not parse: no program loads it.
            if path.components().any(|c| c.as_os_str() == "fixtures")
                && parse_library_file(FileId(1), &text, target, false).is_err()
            {
                continue;
            }

            if let Some(why) = reads_differently(&text, target) {
                wrong.push(format!("{} ({os}, {cpu}) {why}", path.display()));
            }
        }
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A mistake in the header of a library procedure is the error of its first use, the one a full
/// parse of the file gives, and does not keep the rest of the file from loading.
#[test]
fn an_error_in_a_procedure_header_is_found_when_it_is_read() {
    for header in [
        "(a int) -> int",
        "(a: int, b: \"\\q\") -> int",
        "(a: int) -> int #nonsense",
        "(a: int) -> (int",
        "(a: int) -> int -> int",
    ] {
        let text: Arc<str> =
            format!("before :: 1;\nf :: {header} {{ return a; }}\nafter :: () {{ }}\n").into();
        let full = parse_library_file(FileId(1), &text, TARGET, false).expect_err(header);
        let error = match parse_library_file(FileId(1), &text, TARGET, true) {
            Ok(file) => {
                let all = decls(&file);

                assert!(all.iter().all(|d| d.value.is_pending()), "{header}");
                assert!(all[2].value.findings().error.is_none(), "{header}");
                all[1].value.findings().error.cloned().unwrap()
            }
            // A header whose end the scan cannot find is read with the file.
            Err(error) => error,
        };

        assert_eq!(
            (&error.message, error.code, error.span),
            (&full.message, full.code, full.span),
            "{header}"
        );
    }
}

/// The body of a procedure read whole is still left for later when its header is read.
#[test]
fn reading_the_header_of_a_whole_procedure_leaves_its_body() {
    let src = "f :: (a: int) -> int { return a; }\n";
    let file = parse_file_for_target(FileId(1), &src.into(), TARGET).expect("parses");
    let all = decls(&file);

    assert!(all[0].value.is_procedure() && all[0].value.is_pending());

    let [f] = procs(&file).try_into().unwrap();

    assert!(f.body_pending());
    assert_eq!(f.header.params.len(), 1);
    assert_eq!(f.body().unwrap().stmts.len(), 1);
}

/// A plain statement is left for later whole after anything that ends a statement, and reads the
/// same alone, by its range, as it does in its file.
#[test]
fn a_statement_is_left_for_later_whatever_ends_the_one_before() {
    for before in [
        "",
        "a :: 1; ",
        "a :: 1; @note\n",
        "a :: () { }\n",
        "a :: () { } @note @other\n",
        "#scope_file\n",
        "#scope_module // text\n",
        "a :: 1;\n\n#scope_export\n\n",
    ] {
        for statement in ["f :: (a: int) -> int { return a; }", "N :: 1 + 2;"] {
            let text: Arc<str> = format!("{before}{statement}\n").into();
            let file = parse_file_for_target(FileId(1), &text, TARGET).expect("parses");
            let stmt = file.stmts.last().unwrap();
            let StmtKind::Decl(decl) = &stmt.kind else {
                panic!("not a declaration");
            };

            assert!(decl.value.is_pending(), "{text}");

            let range = before.len()..before.len() + statement.len();
            let again = parse_decl_range(FileId(1), &text, range, Some(TARGET)).expect("parses");

            assert!(same_ranges(&again, stmt), "{text}");
        }
    }

    // In a branch the platform takes, whichever statement of it this is.
    for before in [
        "",
        "a :: 1; ",
        "a :: () { }\n",
        "#scope_file\n",
        "a: int; @note\n",
    ] {
        for statement in ["f :: (a: int) -> int { return a; }", "N :: 1 + 2;"] {
            let open = format!("#if OS == .LINUX {{\n{before}");
            let text: Arc<str> = format!("{open}{statement}\n}}\n").into();
            let file = parse_file_for_target(FileId(1), &text, TARGET).expect("parses");
            let StmtKind::StaticIf(branch) = &file.stmts[0].kind else {
                panic!("not an #if");
            };
            let range = open.len()..open.len() + statement.len();
            let again =
                parse_decl_range_in(FileId(1), &text, range, Some(TARGET), 1).expect("parses");

            assert!(
                same_ranges(&again, branch.then_branch.last().unwrap()),
                "{text}"
            );
        }
    }

    // A procedure in a struct is read with the struct, in the file and alone.
    let text: Arc<str> = "S :: struct {\n    f :: (a: int) -> int { return a; }\n}\n".into();
    let file = parse_file_for_target(FileId(1), &text, TARGET).expect("parses");
    let again =
        parse_decl_range(FileId(1), &text, 0..text.len() - 1, Some(TARGET)).expect("parses");

    for stmt in [&again, &file.stmts[0]] {
        let StmtKind::Decl(decl) = &stmt.kind else {
            panic!("not a declaration");
        };
        let Some(ExprKind::Struct(lit)) = decl.value.get().map(|v| &v.kind) else {
            panic!("not a struct");
        };

        let StmtKind::Decl(member) = &lit.body[0].kind else {
            panic!("not a member");
        };

        assert!(!member.value.is_pending());
    }

    assert!(same_ranges(&again, &file.stmts[0]));

    // Not left for later here, because the text goes on after the body; alone it is.
    let text: Arc<str> = "f :: () { } g :: () { }\n".into();
    let file = parse_file_for_target(FileId(1), &text, TARGET).expect("parses");
    let again = parse_decl_range(FileId(1), &text, 0..11, Some(TARGET)).expect("parses");

    assert!(same_ranges(&again, &file.stmts[0]));
}

/// The comparison above finds a mistake in each part that is left for later.
#[test]
fn a_syntax_error_in_a_part_left_for_later_is_found_by_the_library_comparison() {
    let sound: Arc<str> = "a: [] int = int.[1, 2];\nb :: 1;\nf :: () { x := 1; }\n".into();

    assert_eq!(reads_differently(&sound, TARGET), None);

    for (part, broken) in [
        ("[1, 2]", "[1 2]"),
        (":: 1", ":: 1 +"),
        ("x := 1", "x := 1 1"),
    ] {
        let text: Arc<str> = sound.replace(part, broken).into();

        assert!(
            parse_library_file(FileId(1), &text, TARGET, true).is_ok(),
            "{broken} is left for later"
        );
        assert!(reads_differently(&text, TARGET).is_some(), "{broken}");
    }
}

/// Skipping a body in the text, as the parse of a library file does, must give what lexing it
/// gives: the same end for braces in strings, comments and here-strings.
#[test]
fn braces_in_strings_and_comments_do_not_end_a_deferred_body() {
    let src = concat!(
        "a :: () { s := \"}\"; /* } */ t := \"\\\"}\"; // }\n}\n",
        "b :: () { /* { /* } */ } */ u := #string END\n}\nEND\n; }\n",
        "c :: () { x: int @\"}\"; w := .{ 1, 2 }; if x { y(); } }\n",
        "d :: () -> int { return 0; }\n",
    );
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("parses");
    let procs = procs(&file);

    assert_eq!(procs.len(), 4);

    for lit in &procs {
        assert!(lit.body_pending());
        assert!(
            lit.body_findings().error.is_none(),
            "{:?}",
            lit.body_findings().error
        );
    }

    let ends: Vec<_> = procs
        .iter()
        .map(|lit| src[..lit.body_span().unwrap().end as usize].lines().count())
        .collect();

    assert_eq!(ends, [2, 6, 7, 8]);
    assert_eq!(procs[0].body().unwrap().stmts.len(), 2);
    assert_eq!(procs[1].body().unwrap().stmts.len(), 1);
}

/// A body that does not end is read as the lexer reads it, so the file gives the error a full
/// parse gives, not one made up by the skip.
#[test]
fn an_unterminated_body_gives_the_error_a_full_parse_gives() {
    for src in [
        "f :: () { x := 1;",
        "f :: () { x := 1; if y { z(); }",
        "f :: () { x := \"}; }",
        "f :: () { /* } }",
        "f :: () { s := #string END\n}\n",
        "f :: () { g(1,; }\nh :: () { }\n",
        "g :: () { }\nf :: () {",
        "f :: () { @a( }",
    ] {
        let text: Arc<str> = src.into();
        let full = parse_library_file(FileId(0), &text, TARGET, false).unwrap_err();
        let lazy = parse_library_file(FileId(0), &text, TARGET, true);
        // A body with a syntax error is found when it is read, so read every body.
        let lazy = match lazy {
            Ok(file) => procs(&file)
                .iter()
                .find_map(|lit| lit.body_findings().error.cloned())
                .unwrap_or_else(|| panic!("{src:?} parsed")),
            Err(error) => error,
        };

        assert_eq!(
            (&lazy.message, lazy.code, lazy.span),
            (&full.message, full.code, full.span),
            "{src:?}"
        );
    }
}

/// A lexical error inside a skipped body is found when the body is read, with the span lexing
/// the file would give.
#[test]
fn a_lexical_error_in_a_skipped_body_is_found_when_it_is_read() {
    let src = "f :: () {\n    x := \"\\q\";\n}\ng :: () { }\n";
    let text: Arc<str> = src.into();
    let full = parse_library_file(FileId(0), &text, TARGET, false).unwrap_err();
    let file = parse_file_for_target(FileId(0), &text, TARGET).expect("the header parses");
    let [f, g] = procs(&file).try_into().unwrap();

    assert!(g.body_findings().error.is_none());

    let error = f.body_findings().error.expect("the body does not lex");

    assert_eq!((&error.message, error.code), (&full.message, full.code));
    assert_eq!(error.span, full.span);
}

/// Literals made before and after a skipped body keep their values, and a body read later
/// holds its own.
#[test]
fn literals_around_a_skipped_body_keep_their_values() {
    let src = concat!(
        "a :: \"one\"; b :: 1; c :: 2.5; @note_a d :: 3;\n",
        "f :: () { s := \"inside\"; n := 99; g := 7.5; }\n",
        "e :: \"two\"; h :: 4; i :: 6.5; @note_b j :: 5;\n",
    );
    let text: Arc<str> = src.into();
    let full = parse_library_file(FileId(1), &text, TARGET, false).expect("parses");
    let lazy = parse_library_file(FileId(1), &text, TARGET, true).expect("parses");

    let [f] = procs(&lazy).try_into().unwrap();

    assert!(f.body_pending());
    assert_eq!(shape(&full), shape(&lazy));
    assert_eq!(f.body().unwrap().stmts.len(), 3);
}

/// A tree's debug text with the numbers that differ between two parses of the same text (the
/// file, and the ids made in creation order) taken out.
fn debug_shape(tree: &dyn std::fmt::Debug) -> String {
    let text = format!("{tree:?}");
    let mut out = String::new();
    let mut rest = text.as_str();

    while let Some(at) = [rest.find("FileId("), rest.find("AstId(")]
        .into_iter()
        .flatten()
        .min()
    {
        let open = at + rest[at..].find('(').unwrap();
        let close = open + rest[open..].find(')').unwrap();

        out.push_str(&rest[..=open]);
        out.push(')');
        rest = &rest[close + 1..];
    }

    out.push_str(rest);
    out
}

#[test]
fn a_declaration_read_again_by_range_equals_the_one_in_the_full_parse() {
    let src = "a :: 1;\nf :: (x: int) -> int { return x + 1; }\nS :: struct { n: int; }\nb := 2;\nusing P :: #import \"A\";\nQ :: #import \"B\";\n#load \"x.jai\";\nusing b;\n";
    let text: Arc<str> = src.into();
    let full = parse_file_for_target(FileId(0), &text, TARGET).expect("parses");

    let mut start = 0;

    for stmt in &full.stmts {
        // The range of a statement starts where the one before it ended (the span of a
        // statement can start after a keyword that belongs to it, like `using`) and includes the
        // `;` that ends it, which its span does not.
        let mut end = stmt.span.end as usize;

        if src[end..].starts_with(';') {
            end += 1;
        }

        let again = parse_decl_range(FileId(9), &text, start..end, Some(TARGET)).expect("reparses");

        assert_eq!(again.span.file, FileId(9));
        assert!(
            crate::parser::same_shape(&again, stmt),
            "{}\n{}\n{}",
            &src[start..end],
            debug_shape(&again),
            debug_shape(stmt),
        );
        start = end;
    }
}

#[test]
fn a_declaration_read_by_range_keeps_its_body_unparsed() {
    let src = "f :: () { this is not ( parsed }\ng :: () { return; }\n";
    let text: Arc<str> = src.into();
    let end = src.find('\n').unwrap();
    let stmt = parse_decl_range(FileId(1), &text, 0..end, Some(TARGET)).expect("header parses");
    let StmtKind::Decl(decl) = &stmt.kind else {
        unreachable!()
    };
    let Some(ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) else {
        unreachable!()
    };

    assert!(lit.body_pending());
    assert!(lit.body().unwrap().stmts.is_empty());
    assert!(lit.body_findings().error.is_some());
}

#[test]
fn a_range_of_two_statements_is_refused() {
    let text: Arc<str> = "a :: 1;\nb :: 2;\n".into();

    assert!(parse_decl_range(FileId(0), &text, 0..text.len(), Some(TARGET)).is_err());
}

#[test]
fn a_declaration_read_by_range_without_a_target_is_parsed_whole() {
    let src = "f :: () { x := ; }\n";
    let text: Arc<str> = src.into();

    assert!(parse_decl_range(FileId(1), &text, 0..src.len() - 1, None).is_err());
    assert!(parse_decl_range(FileId(1), &text, 0..src.len() - 1, Some(TARGET)).is_ok());
}

/// A statement made again from its stub reads as the full parse's, for every plain constant of
/// the standard library the stub is offered for.
#[test]
fn stubs_of_the_standard_library_read_as_a_full_parse() {
    use super::super::{StubSource, stub_shape, stub_stmt};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();

    // Miri reads one small file: walking and parsing the library takes it far too long.
    if cfg!(miri) {
        files.push(root.join("stdlib/Bindings_Generator/tests/driven/bindings-literals.jai"));
    } else {
        jai_files(&root.join("stdlib"), &mut files);
    }

    let target = TARGET;
    let (mut stubs, mut statements) = (0, 0);

    for path in &files {
        let text: Arc<str> = std::fs::read_to_string(path).unwrap().into();
        let Ok(full) = parse_library_file(FileId(1), &text, target, false) else {
            continue;
        };
        let deferred = parse_library_file(FileId(1), &text, target, true).unwrap();
        let source = StubSource::new(text.clone(), FileId(7), target);

        assert_eq!(full.stmts.len(), deferred.stmts.len());

        for (whole, lazy) in full.stmts.iter().zip(&deferred.stmts) {
            statements += 1;

            let Some(shape) = stub_shape(lazy, &text) else {
                continue;
            };
            let made = stub_stmt(&source, &shape);

            assert!(
                super::super::same_shape(&made, whole),
                "{}: `{}` reads differently as a stub\n{}",
                path.display(),
                shape.name.name,
                {
                    let (a, b) = (debug_shape(&made), debug_shape(whole));
                    let at = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();

                    format!(
                        "{}\n{}",
                        &a[at.saturating_sub(60)..(at + 120).min(a.len())],
                        &b[at.saturating_sub(60)..(at + 120).min(b.len())]
                    )
                }
            );
            stubs += 1;
        }
    }

    // Most of what the library declares is offered.
    // The one file Miri reads is not a sample of the library's declarations.
    let enough = if cfg!(miri) {
        stubs > 0
    } else {
        stubs * 3 > statements
    };

    assert!(enough, "{stubs} of {statements}");
}

/// A stub is compared with its statement by where each body is and the state it is read in, so
/// neither body is parsed: a unit's records check every procedure of it.
#[test]
fn a_stub_reads_as_its_statement_without_parsing_the_bodies() {
    use super::super::{StubSource, stub_shape, stub_stmt};

    let text: Arc<str> = "f :: (x: s64) -> s64 {\n    return x + 1;\n}\n".into();
    let file = parse_library_file(FileId(1), &text, TARGET, true).unwrap();
    let shape = stub_shape(&file.stmts[0], &text).expect("a procedure is offered as a stub");
    let made = stub_stmt(&StubSource::new(text.clone(), FileId(7), TARGET), &shape);

    assert!(super::super::same_shape(&made, &file.stmts[0]));

    let (stub, statement) = (single_proc(&made), single_proc(&file.stmts[0]));

    assert!(stub.body_pending(), "the stub's body was parsed");
    assert!(statement.body_pending(), "the statement's body was parsed");
}

/// What `src`, one statement, is made from again and what the stub gives back, once it is
/// compared with the statement as `same_shape` compares them.
fn through_stub(src: &str) -> Option<crate::ast::Stmt> {
    use super::super::{StubSource, same_shape, stub_shape, stub_stmt};

    let text: Arc<str> = src.into();
    let file = parse_library_file(FileId(1), &text, TARGET, true).unwrap();
    let shape = stub_shape(&file.stmts[0], &text)?;
    let made = stub_stmt(&StubSource::new(text.clone(), FileId(7), TARGET), &shape);
    let whole = parse_library_file(FileId(1), &text, TARGET, false).unwrap();

    assert!(same_shape(&made, &whole.stmts[0]), "`{src}`");
    Some(made)
}

/// The declaration `stmt` is.
fn single_decl(stmt: &crate::ast::Stmt) -> &crate::ast::Decl {
    let StmtKind::Decl(decl) = &stmt.kind else {
        unreachable!()
    };

    decl
}

#[test]
fn a_using_enum_is_a_stub_that_names_its_members_without_reading_them() {
    for src in [
        "using Color :: enum { RED; GREEN :: 5; BLUE; }\n",
        "using Color :: /* why */ enum u8 #specified {\n    // first\n    RED :: 1;\n    GREEN :: RED + 1; @Note\n    BLUE :: 9;\n}\n",
        "using Color ::\n    enum_flags u32 { RED; GREEN; BLUE; }\n",
    ] {
        let made = through_stub(src).expect("a `using` enum is offered as a stub");
        let decl = single_decl(&made);

        assert!(decl.using);

        let members = decl.value.enum_member_names().expect("its members");
        let names: Vec<_> = members.iter().map(|m| m.name.as_str()).collect();

        assert_eq!(names, ["RED", "GREEN", "BLUE"]);

        for member in &members {
            let range = member.span.start as usize..member.span.end as usize;

            assert_eq!(member.span.file, FileId(7));
            assert_eq!(&src[range], member.name.as_str());
        }
    }

    // Asking for the names reads nothing.
    let text: Arc<str> = "using Color :: enum { RED; }\n".into();
    let file = parse_library_file(FileId(1), &text, TARGET, true).unwrap();
    let shape = super::super::stub_shape(&file.stmts[0], &text).unwrap();
    let source = super::super::StubSource::new(text.clone(), FileId(7), TARGET);
    let made = super::super::stub_stmt(&source, &shape);
    let decl = single_decl(&made);

    assert_eq!(decl.value.enum_member_names().unwrap().len(), 1);
    assert!(decl.value.is_pending(), "the enum was parsed");
}

#[test]
fn a_stub_whose_members_are_not_the_enums_reads_differently() {
    use super::super::{StubKind, StubSource, same_shape, stub_shape, stub_stmt};

    let text: Arc<str> = "using Color :: enum { RED; GREEN; }\n".into();
    let file = parse_library_file(FileId(1), &text, TARGET, true).unwrap();
    let shape = stub_shape(&file.stmts[0], &text).unwrap();
    let source = StubSource::new(text.clone(), FileId(7), TARGET);
    let changed = |change: &dyn Fn(&mut Vec<super::super::StubName>)| {
        let mut shape = shape.clone();
        let StubKind::UsingEnum {
            members, ..
        } = &mut shape.kind
        else {
            unreachable!()
        };

        change(members);
        same_shape(&stub_stmt(&source, &shape), &file.stmts[0])
    };

    assert!(changed(&|_| {}));
    assert!(!changed(&|m| {
        m.pop();
    }));
    assert!(!changed(&|m| m[0].name = "BLUE".into()));
    assert!(!changed(&|m| m[1].start += 1));
    assert!(!changed(&|m| m.swap(0, 1)));
}

#[test]
fn a_using_enum_whose_members_are_not_all_written_is_no_stub() {
    for src in [
        "using Color :: enum { RED; #insert \"GREEN;\"; }\n",
        "Base :: enum { A; }\n",
    ] {
        let made = through_stub(src);

        assert!(made.is_none_or(|made| !single_decl(&made).using), "`{src}`");
    }

    assert!(through_stub("using,except(RED) Color :: enum { RED; GREEN; }\n").is_none());
    assert!(through_stub("using Point :: struct { x: s64; }\n").is_none());
}

#[test]
fn a_foreign_variable_is_a_stub() {
    for (src, stars) in [
        ("GUID_X: GUID #elsewhere kernel32;\n", 0),
        ("GUID_X: GUID #elsewhere;\n", 0),
        ("stdin: *FILE #elsewhere libc \"__stdinp\";\n", 1),
        ("table: * *FILE /* two */ #elsewhere libc;\n", 2),
    ] {
        let made = through_stub(src).expect("a foreign variable is offered as a stub");
        let decl = single_decl(&made);
        let mut ty = decl.ty.as_ref().expect("its type");
        let mut found = 0;

        while let ExprKind::Unary(_, inner) = &ty.kind {
            ty = inner;
            found += 1;
        }

        assert_eq!(found, stars, "`{src}`");
        assert!(decl.value.is_none() && decl.foreign().is_some());
    }

    // What a stub does not hold is read from the text.
    for src in [
        "x: s64;\n",
        "x: s64 = 3;\n",
        "x: s64 #align 16 #elsewhere libc;\n",
        "x: s64 #elsewhere libc #no_reset;\n",
        "x: s64 #elsewhere libc; @Note\n",
        "x: [4] s64 #elsewhere libc;\n",
        "x: (s64) #elsewhere libc;\n",
        "x, y: s64 #elsewhere libc;\n",
    ] {
        assert!(through_stub(src).is_none(), "`{src}`");
    }
}

/// The procedure `stmt` declares.
fn single_proc(stmt: &crate::ast::Stmt) -> Arc<ProcLit> {
    let StmtKind::Decl(decl) = &stmt.kind else {
        unreachable!()
    };
    let Some(ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) else {
        unreachable!()
    };

    lit.clone()
}

/// The tokens made for `text`, less the bytes the lexer is charged for being made.
fn tokens_of(text: &Arc<str>) -> (crate::parser::File, u64) {
    let (parsed, work) = crate::work::measure(|| parse_file_for_target(FileId(1), text, TARGET));

    (parsed.unwrap(), work.saturating_sub(text.len() as u64))
}

/// A file made around the text of a branch.
type Shape = fn(&str) -> String;

#[test]
fn an_inactive_platform_branch_costs_the_tokens_of_its_braces_not_of_its_text() {
    let inside: String = (0..400)
        .map(|i| format!("    value_{i} :: (a: s64, b: s64) -> s64 {{ return a + b * {i}; }}\n"))
        .collect();
    // The same number of bytes, as one comment.
    let quiet = format!("    // {}\n", "x".repeat(inside.len() - 8));
    let cases: [(&str, Shape); 2] = [
        ("the branch after `#if`", |body| {
            format!("#if OS == .WINDOWS {{\n{body}}} else {{\n    kept :: 1;\n}}\nafter :: 1;\n")
        }),
        ("the branch after `else`", |body| {
            format!("#if OS == .LINUX {{\n    kept :: 1;\n}} else {{\n{body}}}\nafter :: 1;\n")
        }),
    ];

    for (name, make) in cases {
        let (file, read) = tokens_of(&make(&inside).into());
        let (_, comment) = tokens_of(&make(&quiet).into());
        let skipped = file.stmts.iter().all(|stmt| match &stmt.kind {
            StmtKind::StaticIf(branches) => {
                branches.then_branch.len() + branches.else_branch.len() <= 1
            }
            _ => true,
        });

        assert!(skipped, "{name} was read");
        assert!(
            read < comment + 40,
            "{name}: {read} tokens for 400 declarations, {comment} for a comment of the same size"
        );
    }
}

#[test]
fn a_range_of_declarations_is_read_as_each_of_them() {
    let text: Arc<str> =
        "a :: 1;\nf :: (x: s64) -> s64 { return x; }\n\n// note\nb: s64 = 2;\n".into();
    let stmts = crate::parser::parse_stmts_range(FileId(1), &text, 0..text.len()).unwrap();
    let names: Vec<_> = stmts
        .iter()
        .map(|stmt| match &stmt.kind {
            StmtKind::Decl(decl) => decl.names[0].name.as_str().to_owned(),
            _ => String::from("?"),
        })
        .collect();

    assert_eq!(names, ["a", "f", "b"]);

    let half: Arc<str> = "a :: 1;\nf :: (x: s64) -> s64 { return".into();

    assert!(crate::parser::parse_stmts_range(FileId(1), &half, 0..half.len()).is_err());
}

/// What `StmtKind::Decl` statements of `src` read as, with each value's pending state.
fn pending_names(src: &str) -> Vec<(String, bool)> {
    let file = parse_file_for_target(FileId(0), &src.into(), TARGET).expect("parses");

    decls(&file)
        .iter()
        .map(|d| (d.names[0].name.as_str().to_string(), d.value.is_pending()))
        .collect()
}

#[test]
fn a_value_stepped_over_in_the_text_reads_as_one_parsed_from_tokens() {
    let src = concat!(
        "// first\nA :: 1 + 2;\n",
        "S :: struct {\n    a: s32; // }\n    b: *u8;\n}\n",
        "E :: enum u8 { X; Y; }\n",
        "f :: (a: s32, b: s32) -> s32 #foreign lib;\n",
        "T :: struct #modify { return true; } { c: s32; }\n",
        "U :: union { d: s32; e: float32; } // trailing\n",
        "B :: 5;\n",
    );
    let (names, state): (Vec<_>, Vec<_>) = pending_names(src).into_iter().unzip();

    assert_eq!(names, ["A", "S", "E", "f", "T", "U", "B"]);
    // `T` has more than a body before its fields, so it is parsed now.
    assert_eq!(state, [true, true, true, true, false, true, true]);

    let full = parse_library_file(FileId(1), &src.into(), TARGET, false).expect("parses");
    let lazy = parse_library_file(FileId(1), &src.into(), TARGET, true).expect("parses");

    assert!(shape(&full) == shape(&lazy), "the same tree either way");
}

#[test]
fn the_token_after_a_stepped_over_aggregate_starts_the_next_statement() {
    let src = "S :: struct { a: s32; }\nT :: 1;\nU :: struct { b: s32; } V :: 2;\n";
    let lazy = parse_library_file(FileId(1), &src.into(), TARGET, true);

    // `V` follows `U`'s body on its line: not a statement of its own, as in a full parse.
    assert_eq!(
        lazy.is_err(),
        parse_library_file(FileId(1), &src.into(), TARGET, false).is_err()
    );
}
