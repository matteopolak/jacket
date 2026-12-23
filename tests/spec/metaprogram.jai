// Conformance checks for docs/spec/compile-time/metaprogram.md.
#import "Basic";
#import "Compiler";
#import "File_Utilities";

// Definition: a metaprogram exists only during compilation. A `#run` that changes a global does
// not carry the change into the built program, and the same code runs in both places.
ran_at_compile_time := 0;

poke :: () -> int {
    ran_at_compile_time += 1;
    return ran_at_compile_time;
}

#run poke();

// Forms: code is evaluated inline at the point of use.
TABLE_SIZE :: #run 3 * 7;

// Composition and workspaces.
WORKSPACE_SOURCE :: #string JAI
#import "Basic";
square :: (a: int) -> int { return a * a; }
BAKED :: #run square(9);
main :: () { print("%\n", BAKED); }
JAI

Facts :: struct {
    bodies: [..] string;
    statements_in_edit_target := -1;
    placeholder_values: s64;
    kinds: [..] Code_Node.Kind;
    declaration_is_constant: bool;
    saw_comment_node: bool;
}

// Runs `source` in a workspace without an executable. `edit` makes the metaprogram change the
// body of `target` by prepending a statement.
build :: (name: string, source: string, edit := false) -> Facts, s64 {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);
    facts: Facts;
    edited := false;
    code := -1;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .TYPECHECKED {
            tc := cast(*Message_Typechecked) message;

            for body: tc.procedure_bodies {
                header := body.expression.header;

                array_add(*facts.bodies, copy_string(header.name));

                if header.name != "target" continue;

                // Code arrives as a typed syntax tree, so its members can be read and set.
                if edit && !edited {
                    prefix := compiler_get_nodes(#code {
                        a := 1;
                    });
                    statements: [..] *Code_Node;
                    block := cast(*Code_Block) prefix;

                    for node: block.statements array_add(*statements, node);
                    for node: body.expression.block.statements array_add(*statements, node);

                    body.expression.block.statements = .{ statements.count, statements.data };
                    compiler_modify_procedure(w, body.expression);
                    edited = true;
                    facts.statements_in_edit_target = body.expression.block.statements.count;
                } else if !edit {
                    facts.statements_in_edit_target = body.expression.block.statements.count;
                }
            }

            for decl: tc.declarations {
                array_add(*facts.kinds, decl.expression.kind);

                if decl.expression.name == "LIMIT" facts.declaration_is_constant = (decl.expression.flags & .IS_CONSTANT) != 0;
            }
        }

        if message.kind == .COMPLETE {
            code = cast(s64) (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);

    return facts, code;
}

TARGET :: #string JAI
// A comment the metaprogram never sees.
LIMIT :: 10;
target :: () -> int { return LIMIT; }
main :: () { target(); }
JAI

contains :: (names: [] string, name: string) -> bool {
    for names if it == name return true;
    return false;
}

check_composition :: () {
    // A metaprogram starts a workspace for another program; that program builds with its own
    // settings, runs its own `#run`s, and no executable is produced when asked for none.
    facts, code := build("composed", WORKSPACE_SOURCE);

    assert(code == 0, "a composed workspace completes");
    assert(contains(facts.bodies, "square") && contains(facts.bodies, "main"), "its procedures are type checked");

    // One metaprogram constructs a second, which drives workspaces of its own.
    _, code2 := build("outer", NESTED);

    assert(code2 == 0, "a metaprogram can construct another metaprogram");
}

NESTED :: #string JAI
#import "Basic";
#import "Compiler";
#run {
    inner := compiler_create_workspace("inner");
    options := get_build_options(inner);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, inner);
    compiler_begin_intercept(inner);
    add_build_string("main :: () {}", inner);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(inner);
}
main :: () {}
JAI

check_no_output :: () {
    // `.NO_OUTPUT` keeps the compiler from writing an executable for that workspace; with the
    // default output type the executable is announced.
    FOLDER :: "spec_metaprogram_outputs";

    defer delete_directory_tree(FOLDER);

    for output_type: Build_Options.Output_Type.[.NO_OUTPUT, .EXECUTABLE] {
        w := compiler_create_workspace("output-type");
        options := get_build_options(w);
        options.output_type = output_type;
        options.output_executable_name = "program";
        options.output_path = FOLDER;
        set_build_options(options, w);
        compiler_begin_intercept(w);
        add_build_string("main :: () {}", w);
        wrote := false;

        while true {
            message := compiler_wait_for_message();

            if message.kind == .PHASE && (cast(*Message_Phase) message).phase == .PRE_WRITE_EXECUTABLE wrote = true;
            if message.kind == .COMPLETE break;
        }

        compiler_end_intercept(w);
        assert(wrote == (output_type == .EXECUTABLE), "an executable is written only when output is on");
    }
}

check_messages_and_code :: () {
    facts, code := build("observe", TARGET);

    // Items arrive in dependency order: `LIMIT`, used by `target`, is declared before it is read.
    assert(code == 0, "the observed workspace completes");
    assert(contains(facts.bodies, "target") && contains(facts.bodies, "main"), "declarations are observed");

    // Each declaration arrives with its kind, its expression and its modifiers.
    assert(facts.declaration_is_constant, "`LIMIT :: 10` is marked constant");
    assert(facts.statements_in_edit_target == 1, "the body of `target` is one statement");

    // Code can be modified before it is compiled: the edit adds a statement that a later message shows.
    edited, edit_code := build("edit", TARGET, edit = true);

    assert(edit_code == 0, "a workspace with edited code completes");
    assert(edited.statements_in_edit_target == 2, "the edited body holds the added statement");
}

check_generated_code :: () {
    // A metaprogram generates declarations, and a placeholder takes the value it supplies.
    w := compiler_create_workspace("generated");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("#placeholder GENERATED; main :: () { v := GENERATED; before := Later.{ 4 }; }", w);
    // A struct can be defined after the procedure that refers to it.
    add_build_string("GENERATED :: 12; Later :: struct { a: int; }", w);
    code := -1;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            code = cast(s64) (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);
    assert(code == 0, "generated declarations fill placeholders and late structs");
}

check_errors_and_enforcement :: () {
    // A metaprogram checks what it observes: it finds declarations that break a house style.
    w := compiler_create_workspace("enforce");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("counter := 0; main :: () {}", w);
    violations := 0;
    code := -1;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .TYPECHECKED {
            tc := cast(*Message_Typechecked) message;

            // House style: top-level variables must be constants.
            for tc.declarations {
                if it.expression.name == "counter" && !(it.expression.flags & .IS_CONSTANT) {
                    violations += 1;
                }
            }
        }

        if message.kind == .COMPLETE {
            code = cast(s64) (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);
    assert(violations == 1, "the metaprogram found the mutable declaration");
    assert(code == 0, "observing does not disturb the build");
}

#run check_composition();
#run check_no_output();
#run check_messages_and_code();
#run check_generated_code();
#run check_errors_and_enforcement();

main :: () {
    // The `#run` at the top ran at compile time only; this program starts with the initial value.
    assert(ran_at_compile_time == 0, "a #run's side effects do not reach the built program");
    assert(TABLE_SIZE == 21, "inline #run values");
    assert(poke() == 1, "the same code runs in the built program");
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["workspace output written to files"]
// test.interpreter_only: true
// test.workspace_output: true
