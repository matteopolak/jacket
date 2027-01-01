// Conformance checks for docs/spec/compile-time/metaprogram.md.
#import "Basic";
#import "Compiler";
#import "File_Utilities";
#import "File";
#import "String";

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

// A workspace without an executable, intercepted, with `source` added to it.
watch :: (name: string, source: string) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);

    return w;
}

COMMENTED :: #string JAI
// above the declaration
commented :: () -> int {
    /* before */ a := 1; // after
    /* a block comment
       /* nested */ */
    return a;
}
main :: () { commented(); }
JAI

// metaprogram.md, "Code representation" (`Message_Typechecked` arrays: `all` holds every item) and
// "Compiler messages" (comments are not passed to metaprograms).
check_items_of_a_message :: () {
    w := watch("items", COMMENTED);
    found := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;

        if message.kind != .TYPECHECKED continue;

        tc := cast(*Message_Typechecked) message;
        parts := tc.declarations.count + tc.procedure_headers.count + tc.procedure_bodies.count + tc.structs.count + tc.others.count;

        assert(tc.all.count == parts, "`all` has % items, the separate arrays %", tc.all.count, parts);

        for all: tc.all {
            times := 0;

            for tc.declarations if cast(*Code_Node) it.expression == all.expression times += 1;
            for tc.procedure_headers if cast(*Code_Node) it.expression == all.expression times += 1;
            for tc.procedure_bodies if cast(*Code_Node) it.expression == all.expression times += 1;
            for tc.structs if cast(*Code_Node) it.expression == all.expression times += 1;
            for tc.others if it.expression == all.expression times += 1;

            assert(times == 1, "an item of `all` is in % of the separate arrays", times);
        }

        for tc.procedure_bodies {
            if it.expression.header.name != "commented" continue;

            found = true;
            // `a := 1;` and `return a;` are all there is.
            assert(it.expression.block.statements.count == 2, "a comment is not a statement");

            for node: it.subexpressions assert(node.kind != .NOTE, "a comment is not a note");
        }
    }

    compiler_end_intercept(w);
    assert(found);
}

// metaprogram.md, "Compiler messages": items reach a metaprogram in dependency order. The page does not
// say how the items of one message are ordered among themselves, so this checks messages only: nothing
// is reported in a message before the one that reports what it depends on.
check_dependency_order :: () {
    // `user` needs the struct and the constant declared after it.
    w := watch("dependencies", "user :: () -> int { t: Thing; return t.values.count; } Thing :: struct { values: [COUNT] int; } COUNT :: 3; main :: () { user(); }");
    messages := 0;
    user_at, thing_at, count_at := 0, 0, 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;

        if message.kind != .TYPECHECKED continue;

        tc := cast(*Message_Typechecked) message;

        messages += 1;

        for tc.declarations {
            if it.expression.name == "Thing" thing_at = messages;
            if it.expression.name == "COUNT" count_at = messages;
        }

        for tc.procedure_bodies if it.expression.header.name == "user" user_at = messages;
    }

    compiler_end_intercept(w);
    assert(user_at && thing_at && count_at);
    assert(count_at <= thing_at && thing_at <= user_at, "COUNT in %, Thing in %, user in %", count_at, thing_at, user_at);
}

// metaprogram.md, "Code manipulation": code must type-check before a metaprogram sees it to change it.
check_code_that_does_not_typecheck :: () {
    w := watch("ill typed", "broken :: () { x: int = \"s\"; } main :: () { broken(); }");
    offered := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .TYPECHECKED {
            for (cast(*Message_Typechecked) message).procedure_bodies {
                if it.expression.header.name == "broken" offered = true;
            }
        }

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .COMPILATION_FAILED);
            break;
        }
    }

    compiler_end_intercept(w);
    // The failure was the point of the check.
    compiler_set_workspace_status(.OK, w);
    assert(!offered, "a body with a type error is not handed out");
}

// metaprogram.md, "Composition and workspaces": a running build can turn output off with `do_output`.
check_output_turned_off_while_building :: () {
    FOLDER :: "spec_metaprogram_no_output";

    defer delete_directory_tree(FOLDER);

    w := compiler_create_workspace("turned off");
    options := get_build_options(w);
    options.output_executable_name = "never";
    options.output_path = FOLDER;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("main :: () {}", w);
    announced := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .PHASE {
            phase := (cast(*Message_Phase) message).phase;

            if phase == .TYPECHECKED_ALL_WE_CAN set_build_options_dc(.{ do_output = false }, w);
            if phase == .PRE_WRITE_EXECUTABLE announced = true;
        }

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
    assert(!announced && !file_exists(tprint("%/never", FOLDER)), "no executable after do_output = false");
}

// metaprogram.md, "Scripting": a metaprogram passes source through a preprocessor of its choosing.
check_preprocessor :: () {
    preprocessed := replace("main :: () { total := @@VALUE@@ * 2; #assert @@VALUE@@ == 21; }", "@@VALUE@@", "21");
    w := watch("preprocessed", preprocessed);
    from_a_string := false;

    while true {
        message := compiler_wait_for_message();

        // "Generated code and output": a metaprogram reads details about the code it produced.
        if message.kind == .FILE && (cast(*Message_File) message).from_a_string from_a_string = true;

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE, "the preprocessed source builds");
            break;
        }
    }

    compiler_end_intercept(w);
    assert(from_a_string, "the added text is announced as a file from a string");
}

// metaprogram.md, "Errors and debugging": a metaprogram checks that a procedure refers to nothing
// outside itself. Constants, among them the names of types, are not what is looked for.
outside_names :: (body: *Code_Procedure_Body, nodes: [] *Code_Node) -> [..] string {
    inside: [..] *Code_Declaration;
    outside: [..] string;

    for body.header.arguments array_add(*inside, it);
    for nodes if it.kind == .DECLARATION array_add(*inside, cast(*Code_Declaration) it);

    for nodes {
        if it.kind != .IDENT continue;

        ident := cast(*Code_Ident) it;
        local := false;

        for declaration: inside if declaration.name == ident.name local = true;

        target := ident.resolved_declaration;

        if !local && target && target.flags & .IS_GLOBAL && !(target.flags & .IS_CONSTANT) {
            array_add(*outside, copy_string(ident.name));
        }
    }

    return outside;
}

check_external_references :: () {
    w := watch("purity", "counter := 0; pure :: (a: int) -> int { b := a; return b; } impure :: (a: int) -> int { counter += a; return counter; } main :: () { pure(1); impure(2); }");
    impure_names: [..] string;
    checked := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;

        if message.kind != .TYPECHECKED continue;

        for (cast(*Message_Typechecked) message).procedure_bodies {
            name := it.expression.header.name;

            if name != "pure" && name != "impure" continue;

            outside := outside_names(it.expression, it.subexpressions);

            checked += 1;

            if name == "pure" assert(outside.count == 0, "`pure` refers to %", outside);
            else impure_names = outside;
        }
    }

    compiler_end_intercept(w);
    assert(checked == 2 && impure_names.count == 2 && impure_names[0] == "counter" && impure_names[1] == "counter", "found %", impure_names);
}

// workspaces.md, "Completion and messages": the completion message arrives after the workspace's output
// has been written.
check_output_is_written_before_complete :: () {
    FOLDER :: "spec_metaprogram_written";

    defer delete_directory_tree(FOLDER);

    w := compiler_create_workspace("written");
    options := get_build_options(w);
    options.output_executable_name = "made";
    options.output_path = FOLDER;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("main :: () {}", w);
    path := tprint("%/made%", FOLDER, ifx OS == .WINDOWS then ".exe" else "");
    written := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .PHASE && (cast(*Message_Phase) message).phase == .PRE_WRITE_EXECUTABLE {
            assert(!file_exists(path), "the output is not there when it is announced");
        }

        if message.kind == .COMPLETE {
            written = file_exists(path);
            break;
        }
    }

    compiler_end_intercept(w);
    assert(written, "the output is there when COMPLETE arrives");
}

#run check_composition();
#run check_no_output();
#run check_messages_and_code();
#run check_generated_code();
#run check_errors_and_enforcement();
#run check_items_of_a_message();
#run check_dependency_order();
#run check_code_that_does_not_typecheck();
#run check_output_turned_off_while_building();
#run check_preprocessor();
#run check_external_references();
#run check_output_is_written_before_complete();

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
