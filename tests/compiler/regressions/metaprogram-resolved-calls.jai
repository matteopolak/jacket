// A metaprogram is told which procedure each call runs: the overload chosen and the instance
// made, in every instance of the caller, every expansion of a macro or `#insert`, a default
// argument and a file-scope `#run`.
#import "Basic";
#import "Compiler";
#import "Sort";

PROGRAM :: #string END
#import "Basic";

which :: (a: int) -> int { return 1; }
which :: (a: float) -> int { return 2; }
which :: (a: string) -> int { return 3; }

overloads :: () { which(5); which(1.5); which("x"); }

inner :: (x: $T) {}
outer :: (x: $T) { inner(x); }
instances :: () { outer(5); outer(1.5); outer("x"); }

sized :: ($N: int) -> [N] u8 { r: [N] u8; return r; }
chain :: ($N: int) -> [N] u8 { return sized(N); }
constants :: () { chain(1); chain(3); }

show :: (x: $T) #expand { which(x); }
macros :: () { show(1); show("x"); }

run_code :: (code: Code) #expand { #insert code; }
inserts :: () {
    #insert #code which(2.5);
    for 0..1 { #insert #code which("loop"); }
    run_code(which(7));
}

widened :: (x: $T) #modify { if T == s32 T = s64; return true; } {}
modified :: () { a: s32; b: u8; widened(a); widened(b); }

pick :: (a: int) -> int { return a; }
pick :: (a: float) -> int { return 0; }
defaulted :: (x := pick(1.5)) {}
defaults :: () { defaulted(); }

Names :: struct {
    touch :: (a: int) {}
    touch :: (a: string) {}
}
imported :: () { using Names; touch("x"); }

Pair :: struct { a: int; }
for_expansion :: (p: Pair, body: Code, flags: For_Flags) #expand {
    `it := p.a;
    `it_index := 0;
    #insert body;
}
loops :: () { p: Pair; for p { which("body"); } }

nested :: () {
    local :: () { which(1.5); }
    local();
}

Made :: #run which("constant");

main :: () {
    overloads();
    instances();
    constants();
    macros();
    inserts();
    modified();
    defaults();
    imported();
    loops();
    nested();
    print("%\n", Made);
}
END

type_name :: (type: *Type_Info) -> string {
    if !type return "?";
    if type.type == .ARRAY return tprint("array%", (cast(*Type_Info_Array) type).array_count);
    if type.type == .INTEGER return tprint("int%", type.runtime_size * 8);
    return tprint("%", type.type);
}

// `name(argument types)->return types` of the procedure the call resolved to.
callee :: (call: *Code_Procedure_Call) -> string {
    header := cast(*Code_Procedure_Header) call.resolved_procedure_expression;
    if !header return "unresolved";

    builder: String_Builder;

    print_to_builder(*builder, "%(", header.name);
    for header.arguments print_to_builder(*builder, "%,", type_name(it.type));

    append(*builder, ")");
    for header.returns append(*builder, type_name(it.type));

    return builder_to_string(*builder);
}

note_calls :: (lines: *[..] string, caller: string, node: *Code_Node) {
    if !node return;

    if node.kind == {
        case .PROCEDURE_CALL;
            call := cast(*Code_Procedure_Call) node;

            array_add(lines, sprint("%: %", caller, callee(call)));

            if call.resolved_procedure_expression {
                header := cast(*Code_Procedure_Header) call.resolved_procedure_expression;
                if header.name == "defaulted" note_calls(lines, "default", call.arguments_sorted[0]);
                if header.name == "run_code" note_calls(lines, "argument", call.arguments_sorted[0]);
            }

            if call.macro_expansion_block {
                note_calls(lines, sprint("% in %", caller, callee(call)), call.macro_expansion_block);
            }
        case .BLOCK;
            for (cast(*Code_Block) node).statements note_calls(lines, caller, it);
        case .DIRECTIVE_INSERT;
            note_calls(lines, caller, (cast(*Code_Directive_Insert) node).expansion);
        case .FOR;
            note_calls(lines, caller, (cast(*Code_For) node).block);
        case .RETURN;
            for (cast(*Code_Return) node).arguments_unsorted note_calls(lines, caller, it.expression);
        case .DIRECTIVE_RUN;
            note_calls(lines, caller, (cast(*Code_Directive_Run) node).procedure);
        case .DECLARATION;
            declaration := cast(*Code_Declaration) node;
            expression := declaration.expression;

            if expression && expression.kind == .PROCEDURE_HEADER {
                header := cast(*Code_Procedure_Header) expression;
                if header.body_or_null note_calls(lines, declaration.name, header.body_or_null.block);
            } else {
                note_calls(lines, caller, expression);
            }
        // Nothing else the program declares holds a call.
        case;
    }
}

#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(PROGRAM, w);

    callers := string.["overloads", "outer", "chain", "macros", "inserts", "modified", "defaults", "imported", "loops", "nested"];
    lines: [..] string;

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind != .TYPECHECKED continue;

        typechecked := cast(*Message_Typechecked) message;

        for typechecked.procedure_bodies {
            header := it.expression.header;
            if !array_find(callers, header.name) continue;

            caller := header.name;
            // The instances of `outer` are told apart by what they were made for.
            if caller == "outer" || caller == "chain" {
                caller = tprint("%(%)%", caller, type_name(ifx header.arguments then header.arguments[0].type), ifx header.returns then type_name(header.returns[0].type) else "");
                caller = copy_string(caller);
            }

            note_calls(*lines, caller, (cast(*Code_Procedure_Body) it.expression).block);
        }

        for typechecked.declarations {
            declaration := cast(*Code_Declaration) it.expression;
            if declaration.name == "Made" note_calls(*lines, "Made", declaration.expression);
        }
    }

    compiler_end_intercept(w);

    quick_sort(lines, compare_strings);
    for lines print("%\n", it);

    expected := string.[
        "Made: which(STRING,)int64",
        "argument: which(int64,)int64",
        "chain(int64)array1: sized(int64,)array1",
        "chain(int64)array3: sized(int64,)array3",
        "default: pick(FLOAT,)int64",
        "defaults: defaulted(int64,)",
        "imported: touch(STRING,)",
        "inserts: run_code(CODE,)",
        "inserts: which(FLOAT,)int64",
        "inserts: which(STRING,)int64",
        "local: which(FLOAT,)int64",
        "loops: which(STRING,)int64",
        "macros in show(STRING,): which(STRING,)int64",
        "macros in show(int64,): which(int64,)int64",
        "macros: show(STRING,)",
        "macros: show(int64,)",
        "modified: widened(int64,)",
        "modified: widened(int8,)",
        "nested: local()",
        "outer(FLOAT): inner(FLOAT,)",
        "outer(STRING): inner(STRING,)",
        "outer(int64): inner(int64,)",
        "overloads: which(FLOAT,)int64",
        "overloads: which(STRING,)int64",
        "overloads: which(int64,)int64",
    ];

    assert(lines.count == expected.count, "% calls, expected %", lines.count, expected.count);
    for lines assert(it == expected[it_index], "got \"%\", expected \"%\"", it, expected[it_index]);
}

main :: () {}

// test.interpreter_only: true
// Cites: [@jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree, 0:07:22], [@jblow-2015-04-09-rewriting-dependency-system, 0:39:55]
