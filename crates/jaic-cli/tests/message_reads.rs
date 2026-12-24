//! A TYPECHECKED message leaves out what the build program cannot read. Every way a build program
//! can look at the nodes gives what it would if nothing were left out.
//! Ours: each program is compared with itself plus a call that hands a tree back to the compiler,
//! which needs every node whole.
use std::path::Path;

/// The program the build programs look at.
const PROGRAM: &str = r#"
#import "Basic";
Pair :: struct @Kept { a: int; @Low b: [4] float; Inner :: struct { x: int; } inner: Inner; }
Table :: struct (T: Type, N := 3) { items: [N] T; }
Color :: enum u8 @Shown { RED :: 1; GREEN; }
SIZE :: 4 * 8;
count: int = 3 + SIZE; @Counted
shape: struct { width: float; };
twice :: (x: int, y: Pair) -> int { Local :: struct { z: int; } l: Local; return x * 2 + l.z; } @Pure
largest :: (a: $T, b: T) -> T { if a > b return a; return b; }
main :: () { p: Pair; print("% %\n", twice(largest(1, count), p), Color.RED); }
"#;

/// The declarations every build program shares: `intercept` hands each message to `each`.
const DRIVER: &str = r#"
#import "Basic";
#import "Compiler";

intercept :: (each: (message: *Message_Typechecked), flags: Intercept_Flags = 0) {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, flags);
    add_build_file(tprint("%/program.jai", #filepath), w);

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind == .TYPECHECKED each(cast(*Message_Typechecked) message);
    }

    compiler_end_intercept(w);
}
"#;

/// Makes the build program one that reads everything, whatever else it does.
const WHOLE: &str = r"
#run { hand_back := false; if hand_back compiler_modify_procedure(0, null); }
";

struct Build {
    dir: test_support::TempDir,
}

impl Build {
    fn new(name: &str, source: &str) -> Self {
        let dir = test_support::TempDir::new(name);

        std::fs::write(dir.join("program.jai"), PROGRAM).unwrap();
        std::fs::write(dir.join("build.jai"), format!("{DRIVER}{source}")).unwrap();
        Self {
            dir,
        }
    }

    fn output(&self, args: &[&str]) -> String {
        let output = command(&self.dir).args(args).output().unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();

        assert!(
            output.status.success(),
            "{text}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        text
    }
}

fn command(dir: &Path) -> std::process::Command {
    let mut command = test_support::jaic!();

    command.arg(dir.join("build.jai")).arg("-no_color").env(
        "JAIC_STDLIB",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
    );
    command
}

/// What the build program `source` prints; the same when nothing is left out of its messages.
#[track_caller]
fn sees_everything(name: &str, source: &str) -> String {
    let seen = Build::new(name, source).output(&[]);
    let whole = Build::new(&format!("{name}-whole"), &format!("{WHOLE}{source}")).output(&[]);

    assert_eq!(seen, whole);
    seen
}

#[test]
fn a_copy_of_a_node_is_read_like_the_node() {
    let seen = sees_everything(
        "reads-copy",
        r#"
last: int;
look :: (message: *Message_Typechecked) {
    copies: [..] Code_Declaration;
    items: [..] Typechecked(Code_Declaration);
    for message.declarations { array_add(*copies, it.expression.*); array_add(*items, it); }
    for copies if it.name == "count" print("% %\n", it.expression.kind, it.notes.count);
    for items  if it.name == "SIZE"  print("%\n", it.expression.expression.kind);
}
#run intercept(look);
"#,
    );

    assert!(seen.contains("BINARY_OPERATOR 1"), "{seen}");
}

#[test]
fn the_bytes_of_a_node_are_all_there() {
    // Each way to reach the bytes: `*void`, a pointer to numbers, a struct of the same shape, a
    // union, a view and an integer that holds the address.
    for (name, read) in [
        (
            "void",
            "memcpy(words.data, node, size_of(Code_Declaration));",
        ),
        (
            "words",
            "p := cast(*s64) node; for 0..words.count - 1 words[it] = p[it];",
        ),
        (
            "mirror",
            "Mirror :: struct { words: [WORDS] s64; } words = (cast(*Mirror) node).words;",
        ),
        (
            "union",
            "both: union { node: *Code_Declaration; words: *s64; }; both.node = node; for 0..words.count - 1 words[it] = both.words[it];",
        ),
        (
            "address",
            "at := cast(u64) node; for 0..words.count - 1 words[it] = (cast(*s64) (at + cast(u64) it * 8)).*;",
        ),
    ] {
        let seen = sees_everything(
            &format!("reads-bytes-{name}"),
            &format!(
                r#"
WORDS :: size_of(Code_Declaration) / 8;
look :: (message: *Message_Typechecked) {{
    for message.declarations if it.expression.name == "count" {{
        node := it.expression;
        words: [WORDS] s64;
        {{ {read} }}
        set := 0;
        for words if it set += 1;
        print("%\n", set);
    }}
}}
#run intercept(look);
"#
            ),
        );
        let named = sees_everything(
            &format!("reads-bytes-{name}-count"),
            r#"
look :: (message: *Message_Typechecked) {
    for message.declarations if it.expression.name == "count" print("%\n", (it.expression.expression != null) && (it.expression.type_inst != null));
}
#run intercept(look);
"#,
        );

        assert!(seen.trim().parse::<u32>().unwrap() > 8, "{name}: {seen}");
        assert_eq!(named, "true\n");
    }
}

#[test]
fn a_node_kept_after_its_message_is_whole() {
    // In the same run, in a variable a later run reads, in the context, and in a struct behind
    // pointers and arrays.
    for (name, declare, keep, find) in [
        (
            "global",
            "#no_reset kept: *Code_Struct;",
            "kept = node;",
            "kept",
        ),
        (
            "nested",
            "Keep :: struct { nodes: [..] *Code_Struct; } #no_reset keep: *Keep;",
            "if !keep keep = New(Keep); array_add(*keep.nodes, node);",
            "keep.nodes[0]",
        ),
        (
            "context",
            "#add_context kept: *Code_Struct;",
            "context.kept = node;",
            "context.kept",
        ),
    ] {
        let source = format!(
            r#"
{declare}
look :: (message: *Message_Typechecked) {{
    for message.structs {{
        node := it.expression;
        if node.defined_type && node.defined_type.name == "Pair" {{ {keep} }}
    }}
}}
"#
        );
        let later = sees_everything(
            &format!("reads-kept-{name}"),
            &format!(
                "{source}\n#run intercept(look);\n#run {{ node := {find}; print(\"% % %\\n\", node.block.statements.count, node.notes[0].text, node.l0); }}\n"
            ),
        );

        assert_eq!(later, "4 Kept 3\n", "{name}");
    }
}

#[test]
fn a_result_of_one_run_is_whole_in_another() {
    let seen = sees_everything(
        "reads-result",
        r#"
find :: () -> *Code_Struct {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%/program.jai", #filepath), w);
    found: *Code_Struct;

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind == .TYPECHECKED {
            for (cast(*Message_Typechecked) message).structs if it.expression.defined_type && it.expression.defined_type.name == "Pair" found = it.expression;
        }
    }

    compiler_end_intercept(w);
    return found;
}
FOUND :: #run find();
#run print("% %\n", FOUND.block.statements.count, FOUND.notes[0].text);
"#,
    );

    assert_eq!(seen, "4 Kept\n");
}

#[test]
fn reflection_walks_the_whole_tree() {
    // Through `type_info`, `Any` and a `Type` held in a variable.
    for (name, start) in [
        ("type-info", "walk(*seen, it, type_info(Code_Struct));"),
        (
            "any",
            "a: Any = it.*; walk(*seen, a.value_pointer, cast(*Type_Info_Struct) a.type);",
        ),
        (
            "type",
            "t: Type = Code_Struct; walk(*seen, it, cast(*Type_Info_Struct) t);",
        ),
    ] {
        let seen = sees_everything(
            &format!("reads-reflection-{name}"),
            &format!(
                r#"
Seen :: struct {{ nodes: [..] *void; lists: int; }}
walk :: (seen: *Seen, at: *void, info: *Type_Info_Struct) {{
    if !at || info.name == "Type_Info" || info.name == "Message_File" || array_find(seen.nodes, at) return;
    if seen.nodes.count > 400 return;
    array_add(*seen.nodes, at);
    for info.members {{
        if it.flags & .CONSTANT continue;
        member := at + it.offset_in_bytes;
        if it.type.type == .POINTER {{
            to := (cast(*Type_Info_Pointer) it.type).pointer_to;
            if to.type == .STRUCT walk(seen, (cast(**void) member).*, cast(*Type_Info_Struct) to);
        }} else if it.type.type == .ARRAY {{
            array := cast(*Type_Info_Array) it.type;
            if array.element_type.type == .POINTER && array.array_type == .VIEW {{
                to := (cast(*Type_Info_Pointer) array.element_type).pointer_to;
                view := cast(*[] *void) member;
                seen.lists += view.count;
                if to.type == .STRUCT for view.* walk(seen, it, cast(*Type_Info_Struct) to);
            }}
        }}
    }}
}}
look :: (message: *Message_Typechecked) {{
    seen: Seen;
    for item: message.structs if item.expression.defined_type && item.expression.defined_type.name == "Pair" {{
        it := item.expression;
        {start}
    }}
    if seen.nodes.count print("% %\n", seen.nodes.count, seen.lists);
}}
#run intercept(look);
"#
            ),
        );
        let nodes: u32 = seen.split(' ').next().unwrap().parse().unwrap();

        assert!(nodes > 4, "{name}: {seen}");
    }
}

#[test]
fn the_same_node_is_the_same_pointer_every_way_to_it() {
    let seen = sees_everything(
        "reads-identity",
        r#"
headers: [..] *Code_Node;
look :: (message: *Message_Typechecked) {
    for message.procedure_headers array_add(*headers, it.expression);
    for message.declarations if it.expression.name == "twice" {
        same := 0;
        for h: headers if h == it.expression.expression same += 1;
        for message.all if it.expression == message.declarations[0].expression same += 10;
        print("% %\n", same, it.expression.expression.kind);
    }
}
#run intercept(look);
"#,
    );

    assert_eq!(seen, "11 PROCEDURE_HEADER\n");
}

#[test]
fn what_a_program_writes_to_a_node_stays() {
    let seen = sees_everything(
        "reads-write",
        r#"
other: Code_Node;
look :: (message: *Message_Typechecked) {
    for message.declarations if it.expression.name == "count" {
        it.expression.expression = *other;
        it.expression.name = "renamed";
    }
    for message.all if it.expression.kind == .DECLARATION {
        node := cast(*Code_Declaration) it.expression;
        if node.name == "renamed" print("% %\n", node.expression == *other, node.notes.count);
    }
}
#run intercept(look);
"#,
    );

    assert_eq!(seen, "true 1\n");
}

#[test]
fn other_procedures_get_whole_nodes() {
    // By name, through a procedure value set at run time, through a member it converts to, and
    // through a `using`.
    let seen = sees_everything(
        "reads-procedures",
        r#"
Visitor :: struct { visit: (visitor: *Visitor, node: *Code_Node); total: int; }
visit :: (visitor: *Visitor, node: *Code_Node) {
    if node.kind == .DECLARATION { d := cast(*Code_Declaration) node; if d.expression visitor.total += 1; }
}
deep :: (d: *Code_Declaration) -> int { using d; if type_inst return type_inst.l0; return 0; }
converted :: (d: *Code_Declaration) -> int { return d.notes.count; }
look :: (message: *Message_Typechecked) {
    visitor: Visitor;
    visitor.visit = visit;
    lines, notes := 0;
    for message.declarations {
        visitor.visit(*visitor, it.expression);
        lines += deep(it);
        notes += converted(it.expression);
    }
    if message.declarations.count > 5 print("% % %\n", visitor.total > 5, lines, notes);
}
#run intercept(look);
"#,
    );

    assert!(seen.starts_with("true "), "{seen}");
}

#[test]
fn foreign_code_gets_whole_nodes() {
    let seen = sees_everything(
        "reads-foreign",
        r#"
libc :: #library,system "libc";
memcmp :: (a: *Code_Declaration, b: *Code_Declaration, size: u64) -> s32 #foreign libc;
memmove :: (to: *Copy, from: *Code_Declaration, size: u64) -> *Copy #foreign libc;
Copy :: struct { words: [size_of(Code_Declaration) / 8] s64; }
look :: (message: *Message_Typechecked) {
    for message.declarations if it.expression.name == "count" {
        copy: Copy;
        memmove(*copy, it.expression, size_of(Code_Declaration));
        set := 0;
        for copy.words if it set += 1;
        print("% %\n", set, memcmp(it.expression, it.expression, 8));
    }
}
#run intercept(look);
"#,
    );

    assert!(seen.ends_with(" 0\n"), "{seen}");
}

#[test]
fn every_list_holds_what_is_nested_in_another_item() {
    // Structs inside a struct, in the type of a variable and in a body; nodes under a type and a
    // struct body.
    for (name, count) in [
        ("structs", "total += message.structs.count;"),
        (
            "nodes",
            "for message.declarations total += it.subexpressions.count;",
        ),
        ("headers", "total += message.procedure_headers.count;"),
        ("bodies", "total += message.procedure_bodies.count;"),
        ("all", "total += message.all.count;"),
    ] {
        let seen = sees_everything(
            &format!("reads-lists-{name}"),
            &format!(
                "\ntotal: int;\nlook :: (message: *Message_Typechecked) {{ {count} }}\n#run {{ intercept(look); print(\"%\\n\", total); }}\n"
            ),
        );

        assert!(seen.trim().parse::<u32>().unwrap() > 4, "{name}: {seen}");
    }
}

#[test]
fn intercept_flags_pick_the_same_items() {
    for (name, flags, count) in [
        (
            "notes-all",
            ".SKIP_EXPRESSIONS_WITHOUT_NOTES",
            "message.all.count",
        ),
        (
            "notes-structs",
            ".SKIP_EXPRESSIONS_WITHOUT_NOTES",
            "message.structs.count",
        ),
        ("skip-all", ".SKIP_PROCEDURE_BODIES", "message.all.count"),
    ] {
        let seen = sees_everything(
            &format!("reads-flags-{name}"),
            &format!(
                "\ntotal: int;\nlook :: (message: *Message_Typechecked) {{ total += {count}; }}\n#run {{ intercept(look, {flags}); print(\"%\\n\", total); }}\n"
            ),
        );

        assert!(seen.trim().parse::<u32>().unwrap() > 0, "{name}: {seen}");
    }
}

#[test]
fn a_build_from_the_cache_reads_what_the_first_did() {
    let build = Build::new(
        "reads-cache",
        r#"
#import "Program_Print";
look :: (message: *Message_Typechecked) {
    for message.declarations if it.expression.name == "twice" || it.expression.name == "count" {
        b: String_Builder;
        print_expression(*b, it.expression);
        print("%\n", builder_to_string(*b));
    }
}
#run intercept(look);
"#,
    );
    let cache = build.dir.join("cache");
    let args = ["-cache", cache.to_str().unwrap(), "-A", "warnings"];
    let cold = build.output(&args);

    assert!(cold.contains("x: int"), "{cold}");

    for _ in 0..2 {
        assert_eq!(build.output(&args), cold);
    }
}

/// The number after `label` in what `-timings_raw` prints for `build`.
#[track_caller]
fn measured(build: &Build, label: &str) -> u64 {
    let output = command(&build.dir).arg("-timings_raw").output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix(label))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|blocks| blocks.parse().ok())
        .unwrap_or_else(|| panic!("no {label:?} in {stderr}"))
}

/// Blocks the front end allocated for `source`.
fn allocations(name: &str, source: &str) -> u64 {
    measured(&Build::new(name, source), "jaic-alloc: front end ")
}

/// Records built for the messages of `source`.
#[track_caller]
fn records(name: &str, source: &str) -> u64 {
    measured(&Build::new(name, source), "jaic-stat: message-records ")
}

/// A build program that does `read` with each literal that is the value of a declaration.
fn reads_literals(read: &str) -> String {
    format!(
        r#"
total: int;
look :: (message: *Message_Typechecked) {{
    for message.declarations if it.expression.expression && it.expression.expression.kind == .LITERAL {{
        literal := cast(*Code_Literal) it.expression.expression;
        {read}
    }}
}}
#run {{ intercept(look); print("%\n", total); }}
"#
    )
}

#[test]
fn the_value_of_a_literal_costs_no_other_node() {
    let kind = reads_literals("total += literal.l0;");
    let value = reads_literals(
        "if literal.value_type == .NUMBER total += literal._s64; if literal.value_type == .STRING total += literal._string.count;",
    );
    let built = records("reads-literal-kind", &kind);

    sees_everything("reads-literal", &value);
    assert_eq!(records("reads-literal-value", &value), built);
    assert!(built * 2 < records("reads-literal-whole", &format!("{WHOLE}{kind}")));
}

#[test]
fn a_struct_generated_from_the_type_table_costs_no_node() {
    let plain = reads_literals("if literal.value_type == .NUMBER total += literal._s64;");
    // The run in the `#insert` has a type table, whether the program asks for it or not.
    let generated = r#"
Known :: struct { id: int; }
Generated :: struct {
    #insert -> string {
        info := cast(*Type_Info) Known;
        return tprint("size: [%] u8;", info.runtime_size);
    }
}
#run { g: Generated; print("%\n", g.size.count); }
"#;
    let table = r#"
#run { found := 0; for get_type_table() if it.type == .STRUCT found += 1; print("%\n", found > 0); }
"#;
    let built = records("reads-table-none", &plain);

    for (name, extra) in [("insert", generated), ("table", table)] {
        let source = format!("{extra}{plain}");

        sees_everything(&format!("reads-table-{name}"), &source);
        assert_eq!(
            records(&format!("reads-table-{name}-cost"), &source),
            built,
            "{name}"
        );
    }
}

#[test]
fn what_the_built_program_reflects_on_costs_no_node() {
    let reads = reads_literals("total += literal.l0;");
    let build = |name: &str, source: &str| {
        let build = Build::new(name, source);
        let own = r#"
#import "Compiler";
Node_Holder :: struct { node: *Code_Node; }
holder: Node_Holder;
Rows :: struct { #insert -> string { return tprint("rows: [%] u8;", (cast(*Type_Info) Code_Struct).runtime_size); } }
#run { found := 0; for get_type_table() if it.type == .STRUCT found += 1; assert(found > 0); }
"#;

        std::fs::write(build.dir.join("program.jai"), format!("{PROGRAM}{own}")).unwrap();
        measured(&build, "jaic-stat: message-records ")
    };
    let read = build("reads-built", &reads);
    let whole = build("reads-built-whole", &format!("{WHOLE}{reads}"));

    assert!(read * 2 < whole, "read {read}, everything {whole}");
}

/// A build program that keeps a declaration in a global and reads it after its messages. The later
/// runs see `kept` when it is `#no_reset`.
fn keeps_a_node(find: &str) -> String {
    format!(
        r#"
kept: *Code_Node;
look :: (message: *Message_Typechecked) {{
    for message.declarations if it.expression.name == "count" {find}
}}
report :: () {{ at := make_location(kept); print("%\n", at.line_number); }}
"#
    )
}

#[test]
fn a_node_kept_for_the_same_run_costs_no_other_node() {
    let kept = keeps_a_node("kept = it.expression;");
    let same_run = format!("{kept}#run {{ intercept(look); report(); }}\n");
    // `later` is only declared by the program: nothing starts it.
    let unused = format!("{same_run}later :: (n: int) -> int {{ return n; }}\n#run later(1);\n");
    // An `#if` whose condition is known loads nothing more.
    let decided = format!("{same_run}#if OS == .NONE {{ #load \"nothing.jai\"; }}\n");
    let direct = format!(
        "{}#run intercept(look);\n",
        keeps_a_node("{ at := make_location(it.expression); print(\"%\\n\", at.line_number); }")
    );
    let built = records("reads-kept-direct", &direct);

    assert_eq!(sees_everything("reads-kept-same", &same_run), "7\n");
    assert_eq!(records("reads-kept-same-cost", &same_run), built);
    assert_eq!(records("reads-kept-unused", &unused), built);
    assert_eq!(records("reads-kept-decided", &decided), built);
    assert!(built * 2 < records("reads-kept-whole", &format!("{WHOLE}{direct}")));
}

#[test]
fn a_kept_node_is_whole_for_code_that_runs_later() {
    // A run through a procedure that is checked already, an `#insert` in a body, code the program
    // makes as text, and an untyped variable.
    let base = format!(
        "#no_reset {}",
        keeps_a_node("kept = it.expression;").trim_start()
    );
    let reads = "deep :: () -> int { d := cast(*Code_Declaration) kept; return d.notes.count * 10 + d.expression.l0; }\n";

    for (name, rest) in [
        (
            "procedure",
            "through :: () { print(\"%\\n\", deep()); }\n#run { intercept(look); if !kept through(); }\n#run through();\n",
        ),
        (
            "insert",
            "#run intercept(look);\nlate :: () { #insert -> string { print(\"%\\n\", deep()); return \"\"; } }\n#run late();\n",
        ),
        (
            "text",
            "#run intercept(look);\n#run { #insert \"print(\\\"%\\\\n\\\", deep());\"; }\n",
        ),
        (
            "string",
            "#run intercept(look);\nname :: () -> string { return \"deep\"; }\n#run { print(\"%\\n\", #insert -> string { return tprint(\"%()\", name()); }); }\n",
        ),
        (
            "initializer",
            "#run intercept(look);\nSeen :: struct { node: *Code_Node; notes: int; }\nother: Seen = #run pick();\npick :: () -> Seen { return .{ null, deep() }; }\n#run print(\"%\\n\", other.notes);\n",
        ),
        (
            "constant",
            "#run intercept(look);\nSEEN :: #run deep();\n#run print(\"%\\n\", SEEN);\n",
        ),
    ] {
        let seen = sees_everything(
            &format!("reads-later-{name}"),
            &format!("{base}{reads}{rest}"),
        );

        assert_eq!(seen, "17\n", "{name}");
    }

    for (name, declare, keep, find) in [
        (
            "any",
            "#no_reset slot: Any;",
            "slot = it.expression.*;",
            "cast(*Code_Declaration) slot.value_pointer",
        ),
        (
            "void",
            "#no_reset slot: *void;",
            "slot = it.expression;",
            "cast(*Code_Declaration) slot",
        ),
        (
            "procedure-value",
            "#no_reset slot: () -> *Code_Declaration; #no_reset held: *Code_Declaration;",
            "{ held = it.expression; slot = () -> *Code_Declaration { return held; }; }",
            "slot()",
        ),
    ] {
        let seen = sees_everything(
            &format!("reads-slot-{name}"),
            &format!(
                "\n{declare}\nlook :: (message: *Message_Typechecked) {{ for message.declarations if it.expression.name == \"count\" {keep} }}\n#run intercept(look);\n#run {{ d := {find}; print(\"% %\\n\", d.notes.count, d.expression.l0); }}\n"
            ),
        );

        assert_eq!(seen, "1 7\n", "{name}");
    }
}

#[test]
fn a_program_that_reads_names_does_not_pay_for_the_rest() {
    let body = |read: &str| {
        format!(
            "\ntotal: int;\nlook :: (message: *Message_Typechecked) {{ {read} }}\n#run {{ intercept(look); print(\"%\\n\", total); }}\n"
        )
    };
    // A struct only pointed to is never laid out; what it would hold does not matter.
    let names = format!(
        "Holder :: struct (T: Type) {{ node: *T; }}\nholder: *Holder(int);\n{}",
        body("for message.declarations total += it.expression.name.count; if holder total += 1;")
    );
    let unread = allocations("reads-cost-none", &body(""));
    let named = allocations("reads-cost-names", &names);
    let whole = allocations("reads-cost-whole", &format!("{WHOLE}{names}"));

    assert!(
        (named - unread) * 50 < whole - unread,
        "names {named}, nothing {unread}, everything {whole}"
    );
}
