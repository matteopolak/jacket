// Conformance for docs/spec/compile-time/workspaces.md. The checks run at compile time, in `#run` blocks.
#import "Basic";
#import "Compiler";

PROGRAM :: #string JAI
#import "Basic";
helper :: () -> int { return 5; }
main :: () { print("unused\n"); }
JAI

// A program with its own global data, changed by a #run: the data belongs to the workspace.
GLOBAL_DATA :: #string JAI
#import "Basic";
#no_reset counter := 0;
#run { counter += 1; assert(counter == 1); }
#run { counter += 1; assert(counter == 2); }
main :: () {}
JAI

// The target is itself a metaprogram: its #run drives a workspace of its own.
NESTED :: #string JAI
#import "Basic";
#import "Compiler";
#run {
    inner := compiler_create_workspace("innermost");
    options := get_build_options(inner);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, inner);
    compiler_begin_intercept(inner);
    add_build_string("main :: () {}", inner);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE);
            break;
        }
    }
    compiler_end_intercept(inner);
}
main :: () {}
JAI

Event :: struct {
    kind: type_of(Message.kind);
    phase: s64 = -1;
    workspace: Workspace;
}

// Compiles `source` in the intercepted workspace `w`, returning its events and its completion code.
drain :: (w: Workspace, events: *[..] Event) -> s64 {
    code := -1;

    while true {
        message := compiler_wait_for_message();
        event := Event.{ kind = message.kind, workspace = message.workspace };

        if message.kind == .PHASE event.phase = cast(s64) (cast(*Message_Phase) message).phase;

        array_add(events, event);

        if message.kind == .COMPLETE && message.workspace == w {
            code = cast(s64) (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    return code;
}

make_workspace :: (name: string) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);

    return w;
}

compile :: (name: string, source: string, events: *[..] Event) -> s64 {
    w := make_workspace(name);

    compiler_begin_intercept(w);
    add_build_string(source, w);
    code := drain(w, events);

    compiler_end_intercept(w);

    return code;
}

check_model :: () {
    // Workspace model: a workspace is an ID, and each creation makes a new one.
    first := compiler_create_workspace("first");
    second := compiler_create_workspace("second");

    assert(first != second && cast(s64) first != cast(s64) second, "each workspace has its own id");
    assert(size_of(Workspace) == size_of(s64), "a workspace value is an integer id");
    assert(get_current_workspace() != first && get_current_workspace() != second, "the code that is compiling runs in its own workspace");
    assert(get_current_workspace() == get_current_workspace(), "the current workspace is stable");

    // Each workspace has its own build options: a default executable, changed per workspace.
    assert(get_build_options(first).output_type == .EXECUTABLE, "the default output type is an executable");
    debug := get_build_options(first);
    release := get_build_options(second);

    debug.output_executable_name = "debug-build";
    release.output_executable_name = "release-build";
    debug.output_type = .NO_OUTPUT;
    release.output_type = .NO_OUTPUT;
    set_build_options(debug, first);
    set_build_options(release, second);
    assert(get_build_options(first).output_executable_name == "debug-build", "options of the first workspace");
    assert(get_build_options(second).output_executable_name == "release-build", "options of the second workspace");
    assert(get_build_options(first).output_type == .NO_OUTPUT, "a workspace made without an executable");
    assert(get_build_options(get_current_workspace()).output_type == get_build_options().output_type, "get_build_options defaults to the current workspace");

    compiler_destroy_workspace(first);
    compiler_destroy_workspace(second);
}

check_isolation :: () {
    // Global data used by one workspace's code has no effect on another's: both counters start at zero.
    events: [..] Event;
    one := compile("isolated-one", GLOBAL_DATA, *events);
    two := compile("isolated-two", GLOBAL_DATA, *events);

    assert(one == 0 && two == 0, "workspaces do not share global data");

    // A name defined in one workspace is unknown in another.
    defines := make_workspace("defines");

    add_build_string("only_here :: 17; main :: () {}", defines);
    asks := make_workspace("asks");

    compiler_begin_intercept(asks);
    add_build_string("#assert !#exists(only_here); main :: () {}", asks);
    code := drain(asks, *events);

    compiler_end_intercept(asks);
    assert(code == 0, "a workspace cannot see the declarations of another");
}

check_creation :: () {
    // Creating a workspace is a compile-time operation, and can fail.
    w := compiler_create_workspace("created");

    assert(!!w, "a created workspace is not the failure value");

    // Source files can be added: a string, and a file from disk.
    events: [..] Event;
    from_string := compile("from-string", PROGRAM, *events);

    assert(from_string == 0, "a string adds source to a workspace");

    path := tprint("%/modules/workspace_input.jai", #filepath);
    file_workspace := make_workspace("from-file");

    compiler_begin_intercept(file_workspace);
    add_build_file(path, file_workspace);
    from_file := drain(file_workspace, *events);

    compiler_end_intercept(file_workspace);
    assert(from_file == 0, "a file adds source to a workspace");

    // While a workspace compiles, code may create a further workspace.
    nested := compile("nested", NESTED, *events);

    assert(nested == 0, "a target workspace may run a metaprogram of its own");

    // A workspace with an output type of no output compiles and runs its compile-time code.
    option := make_workspace("no-output");

    assert(get_build_options(option).output_type == .NO_OUTPUT, "NO_OUTPUT");
}

check_messages :: () {
    // Completion and messages: files, then the parsed phase, then typechecking; COMPLETE is last.
    events: [..] Event;
    code := compile("order", PROGRAM, *events);

    assert(code == 0, "a workspace that compiles completes without an error");

    parsed := -1;
    first_typechecked_all := -1;
    first_file := -1;
    last_file_before_parsed := -1;

    for events {
        if it.kind == .FILE {
            if first_file < 0 first_file = it_index;
            if parsed < 0 last_file_before_parsed = it_index;
        }

        if it.kind == .PHASE && it.phase == 0 && parsed < 0 parsed = it_index;
        if it.kind == .PHASE && it.phase == 1 && first_typechecked_all < 0 first_typechecked_all = it_index;
    }

    assert(first_file >= 0 && parsed > last_file_before_parsed, "files come before all source code is parsed");
    assert(first_typechecked_all > parsed, "typechecking everything follows parsing");
    assert(events[first_typechecked_all - 1].kind == .TYPECHECKED, "a typechecked message comes right before the phase");
    assert(events[events.count - 1].kind == .COMPLETE, "the completion message ends the stream");

    first_import := -1;

    for events if it.kind == .IMPORT {
        first_import = it_index;
        break;
    }

    assert(first_import >= 0 && first_import < first_file, "an import precedes the first file");

    // One listener receives the messages of several workspaces.
    a := make_workspace("listen-a");
    b := make_workspace("listen-b");

    compiler_begin_intercept(a);
    compiler_begin_intercept(b);
    add_build_string("main :: () {}", a);
    add_build_string("main :: () {}", b);
    seen_a, seen_b := false, false;
    all: [..] Event;

    while !(seen_a && seen_b) {
        message := compiler_wait_for_message();

        array_add(*all, Event.{ kind = message.kind, workspace = message.workspace });

        if message.kind == .COMPLETE {
            if message.workspace == a seen_a = true;
            if message.workspace == b seen_b = true;
        }
    }

    compiler_end_intercept(a);
    compiler_end_intercept(b);
    assert(seen_a && seen_b, "one listener receives messages about several workspaces");

    // Build status can be switched to failed and back to okay, and COMPLETE carries the status the build ends with.
    {
        recovering := make_workspace("recovering");

        compiler_begin_intercept(recovering);
        add_build_string("main :: () {}", recovering);
        compiler_set_workspace_status(.FAILED, recovering);
        compiler_set_workspace_status(.OK, recovering);
        recovered := drain(recovering, *events);

        compiler_end_intercept(recovering);
        assert(recovered == 0, "a build switched back to okay completes without an error");
    }
}

// The same name for a different type in each workspace, each checked by its own program.
NARROW_THING :: "Thing :: struct { x: int; } #assert size_of(Thing) == 8; main :: () {}";
WIDE_THING :: "Thing :: struct { x, y: int; } #assert size_of(Thing) == 16; main :: () {}";

// Reads its own options and workspace while it is compiled.
OWN_OPTIONS :: #string JAI
#import "Basic";
#import "Compiler";
#run {
    assert(get_name() == "own options");

    options := get_build_options();
    current := get_build_options(get_current_workspace());

    assert(options.output_type == .NO_OUTPUT && current.output_type == .NO_OUTPUT);
    assert(options.compile_time_command_line.count == 2);
    assert(options.compile_time_command_line[0] == "alpha" && options.compile_time_command_line[1] == "beta");
}
main :: () {}
JAI

// workspaces.md, "Workspace model" and "Build options and output type".
check_own_types_and_options :: () {
    events: [..] Event;

    assert(compile("narrow", NARROW_THING, *events) == 0, "a workspace has its own types");
    assert(compile("wide", WIDE_THING, *events) == 0, "another workspace gives the name another type");

    w := make_workspace("own options");
    options := get_build_options(w);
    options.compile_time_command_line = string.["alpha", "beta"];
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(OWN_OPTIONS, w);
    code := drain(w, *events);

    compiler_end_intercept(w);
    assert(code == 0, "the code of a workspace sees the options of that workspace");
}

// directives-run.md, "Execution location": the workspace of a `#run` is the one holding its code.
check_workspace_of_a_run :: () {
    events: [..] Event;
    w := make_workspace("holds its run");

    compiler_begin_intercept(w);
    add_build_string(tprint("#import \"Basic\"; #import \"Compiler\"; #run assert(cast(s64) get_current_workspace() == %); main :: () {}", cast(s64) w), w);
    code := drain(w, *events);

    compiler_end_intercept(w);
    assert(code == 0, "a #run belongs to the workspace of the code around it");
}

#run check_model();
#run check_isolation();
#run check_creation();
#run check_messages();
#run check_own_types_and_options();
#run check_workspace_of_a_run();

// Source added to the workspace that is compiling defines a placeholder right away.
#placeholder FILLED_IN;
#run add_build_string("FILLED_IN :: 17;", -1);
#assert FILLED_IN == 17;

// A warning is reported without stopping the compile.
#run compiler_report("workspaces: this warning is expected", mode = .WARNING);

main :: () {
    assert(FILLED_IN == 17, "a placeholder defined by added source");
    print("ok\n");
}

// test.interpreter_only: true
// test.warning_contains: "workspaces: this warning is expected"
