// Conformance checks for docs/spec/compile-time/messages.md. Each check runs a workspace at compile time
// and reads its messages.
#import "Basic";
#import "Compiler";
#import "String";

NO_IMPORT :: "main :: () {}";

WITH_IMPORT :: #string JAI
#import "Basic";
#import "Random";
helper :: (a: int) -> int { return a + 1; }
main :: () { print("%\n", helper(1)); }
JAI

NOTED :: #string JAI
kept :: () {} @keep
dropped :: () {}
main :: () { kept(); dropped(); }
JAI

Events :: struct {
    kinds: [..] type_of(Message.kind);
    phases: [..] Message_Phase.Phase;
    files: s64;
    imports: s64;
    bodies: [..] string;
    declarations: [..] string;
    waiting_at_end := -1;
    workspaces: [..] Workspace;
    error_code: type_of(Message_Complete.error_code);
    last_was_complete: bool;
    after_complete: s64;
}

// Builds `source` in a fresh workspace without an executable and gathers what the compiler sends.
// `on_phase` may add code mid-build.
gather :: (name: string, source: string, flags: Intercept_Flags = 0, add_after_typecheck := "") -> Events, Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, flags);
    add_build_string(source, w);
    events: Events;
    added := false;

    // Each call releases the previous message, so what we keep is copied out of it.
    while true {
        message := compiler_wait_for_message();

        if !message break;

        array_add(*events.kinds, message.kind);
        array_add_if_new(*events.workspaces, message.workspace);

        if message.kind == {
            case .FILE;
                events.files += 1;
            case .IMPORT;
                events.imports += 1;
            case .PHASE;
                phase := cast(*Message_Phase) message;

                array_add(*events.phases, phase.phase);

                if phase.phase == .TYPECHECKED_ALL_WE_CAN {
                    events.waiting_at_end = phase.num_items_waiting_to_typecheck;

                    if add_after_typecheck.count && !added {
                        added = true;
                        add_build_string(add_after_typecheck, w);
                    }
                }
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;

                for typechecked.procedure_bodies array_add(*events.bodies, copy_string(it.expression.header.name));
                for typechecked.declarations array_add(*events.declarations, copy_string(it.expression.name));
            case;
        }

        if events.last_was_complete events.after_complete += 1;

        if message.kind == .COMPLETE {
            events.last_was_complete = true;
            events.error_code = (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);

    return events, w;
}

array_add_if_new :: (array: *[..] $T, value: T) {
    for array.* if it == value return;
    array_add(array, value);
}

index_of_phase :: (events: Events, phase: Message_Phase.Phase) -> s64 {
    for events.phases if it == phase return it_index;
    return -1;
}

contains :: (names: [] string, name: string) -> bool {
    for names if it == name return true;
    return false;
}

check_retrieving_messages :: () {
    events, w := gather("retrieve", NO_IMPORT);

    // The loop stops when the compiler has nothing more; the last message of a workspace is COMPLETE,
    // it is the only one, and it reports no failure here.
    assert(events.kinds[events.kinds.count - 1] == .COMPLETE, "the last message is COMPLETE");
    assert(events.after_complete == 0, "nothing follows COMPLETE");
    assert(events.error_code == .NONE, "a good build completes with NONE");

    // The value identifies the workspace that produced the message.
    assert(events.workspaces.count == 1 && events.workspaces[0] == w, "messages name their workspace");

    // The call receives events from every workspace being intercepted.
    a := compiler_create_workspace("first");
    b := compiler_create_workspace("second");

    for ws: Workspace.[a, b] {
        options := get_build_options(ws);
        options.output_type = .NO_OUTPUT;
        set_build_options(options, ws);
        compiler_begin_intercept(ws);
        add_build_string(NO_IMPORT, ws);
    }

    seen_a, seen_b, completed := false, false, 0;

    while completed < 2 {
        message := compiler_wait_for_message();

        if message.workspace == a seen_a = true;
        if message.workspace == b seen_b = true;
        if message.kind == .COMPLETE completed += 1;
    }

    assert(!compiler_wait_for_message(), "no messages remain after the last COMPLETE");
    compiler_end_intercept(a);
    compiler_end_intercept(b);
    assert(seen_a && seen_b, "one loop sees the messages of both workspaces");
}

check_message_kinds :: () {
    plain, _ := gather("plain", NO_IMPORT);
    imported, _ := gather("imported", WITH_IMPORT);

    // A FILE message arrives for each file loaded, so importing a module adds some.
    assert(plain.files >= 1, "the string is a file");
    assert(imported.files > plain.files, "importing a module adds FILE messages");
    assert(imported.imports > plain.imports, "an import is announced");

    // Completion: the data structures are finished at COMPLETE and the status is on the message.
    assert(imported.error_code == .NONE, "COMPLETE carries the status");

    // Phase messages arrive as compilation reaches each step, in order.
    parsed := index_of_phase(imported, .ALL_SOURCE_CODE_PARSED);
    checked := index_of_phase(imported, .TYPECHECKED_ALL_WE_CAN);

    assert(parsed >= 0 && checked > parsed, "ALL_SOURCE_CODE_PARSED comes before TYPECHECKED_ALL_WE_CAN");

    // TYPECHECKED_ALL_WE_CAN reports the items still waiting; 0 means nothing is left.
    assert(imported.waiting_at_end == 0, "nothing waits when the last typecheck phase is reported");

    // TYPECHECKED messages list what code was checked, and its declarations can be inspected.
    assert(contains(imported.bodies, "main") && contains(imported.bodies, "helper"), "bodies are reported");
    assert(contains(imported.declarations, "helper"), "declarations are reported");
}

check_added_code :: () {
    // Code added while compilation runs is parsed and checked, and the phase is reported again.
    events, _ := gather("added", NO_IMPORT, add_after_typecheck = "later :: (a: int) -> int { return a; }");
    checks := 0;

    for events.phases if it == .TYPECHECKED_ALL_WE_CAN checks += 1;

    assert(checks >= 2, "TYPECHECKED_ALL_WE_CAN is reported again after added code");
    assert(contains(events.declarations, "later"), "added code is type checked");
    assert(events.waiting_at_end == 0, "nothing waits at the end");
}

check_interception_flags :: () {
    // Interception can be restricted: with SKIP_PROCEDURE_BODIES no body arrives, and every other
    // message still does.
    events, _ := gather("flags", WITH_IMPORT, .SKIP_PROCEDURE_BODIES);

    assert(events.bodies.count == 0, "SKIP_PROCEDURE_BODIES omits bodies");
    assert(contains(events.declarations, "helper"), "declarations still arrive");
    assert(events.kinds[events.kinds.count - 1] == .COMPLETE, "COMPLETE still arrives");

    // Interception can also be restricted to declarations that have notes.
    noted, _ := gather("noted", NOTED, .SKIP_EXPRESSIONS_WITHOUT_NOTES);

    assert(contains(noted.bodies, "kept") && !contains(noted.bodies, "dropped"), "only noted procedures are reported");
}

check_leaving_early :: () {
    // Leaving the loop before COMPLETE discards the waiting messages; a later workspace still works.
    w := compiler_create_workspace("early");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(WITH_IMPORT, w);
    message := compiler_wait_for_message();

    assert(message != null && message.kind != .COMPLETE, "an early message");
    compiler_end_intercept(w);

    events, _ := gather("after-early", NO_IMPORT);

    assert(events.error_code == .NONE, "a later workspace is unaffected");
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

// messages.md, "Message kinds": COMPLETE marks the end, and only its status says whether the build passed.
check_completion_of_a_failed_build :: () {
    w := watch("failing", "main :: () { x: int = \"not a number\"; }");

    while true {
        message := compiler_wait_for_message();

        if message.kind != .COMPLETE continue;

        assert(message.workspace == w);
        assert((cast(*Message_Complete) message).error_code == .COMPILATION_FAILED, "a build with a type error completes as failed");
        break;
    }

    assert(!compiler_wait_for_message(), "nothing follows the COMPLETE of a failed build");
    compiler_end_intercept(w);
    // The failure was the point of the check, so it must not fail this file.
    compiler_set_workspace_status(.OK, w);
}

// messages.md, "Declaration messages": one FILE message for each file loaded.
check_each_file_once :: () {
    w := watch("once", "#import \"Basic\"; #import \"Basic\"; #import \"String\"; main :: () {}");
    files: [..] string;
    basic := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;

        if message.kind != .FILE continue;

        name := copy_string((cast(*Message_File) message).fully_pathed_filename);

        for files assert(it != name, "the file % was announced twice", name);

        array_add(*files, name);

        if ends_with(name, "Basic/module.jai") basic += 1;
    }

    compiler_end_intercept(w);
    assert(basic == 1, "a module imported twice is one file");
}

// messages.md, "Declaration messages": a TYPECHECKED message carries the syntax tree of each procedure it
// lists, with type annotations.
check_trees_are_typed :: () {
    w := watch("typed trees", "half :: (a: int) -> float64 { return cast(float64) a / 2.0; } main :: () { half(1); }");
    divisions := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;

        if message.kind != .TYPECHECKED continue;

        for (cast(*Message_Typechecked) message).procedure_bodies {
            if it.expression.header.name != "half" continue;

            for node: it.subexpressions {
                if node.kind != .BINARY_OPERATOR continue;

                assert(node.type == type_info(float64), "the division is typed float64");
                divisions += 1;
            }
        }
    }

    compiler_end_intercept(w);
    assert(divisions == 1, "the body of `half` came with its nodes");
}

// messages.md, "Ending interception": the messages still waiting are cleared, and the other
// workspaces go on.
check_end_of_one_of_two :: () {
    left := watch("left", "main :: () {}");
    right := watch("right", "main :: () {}");

    compiler_wait_for_message();
    compiler_end_intercept(left);
    completed := false;

    while true {
        message := compiler_wait_for_message();

        if !message break;

        assert(message.workspace == right, "no message of a workspace whose interception ended");

        if message.kind == .COMPLETE completed = true;
    }

    compiler_end_intercept(right);
    assert(completed, "the other workspace completes");
}

// workspaces.md, "Threads and memory": syntax trees handed to a metaprogram stay valid.
check_trees_stay_valid :: () {
    w := watch("kept", "answer :: () -> int { return 12345; } main :: () { answer(); }");
    body: *Code_Procedure_Body;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .TYPECHECKED {
            for (cast(*Message_Typechecked) message).procedure_bodies {
                if it.expression.header.name == "answer" body = it.expression;
            }
        }

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);

    // Another build, so that anything the compiler would reuse has been reused.
    gather("later build", WITH_IMPORT);

    statement := cast(*Code_Return) body.block.statements[0];
    literal := cast(*Code_Literal) statement.arguments_unsorted[0].expression;

    assert(body.header.name == "answer" && literal._s64 == 12345 && body.enclosing_load != null, "the tree is still readable");
}

#run check_retrieving_messages();
#run check_message_kinds();
#run check_added_code();
#run check_interception_flags();
#run check_leaving_early();
#run check_completion_of_a_failed_build();
#run check_each_file_once();
#run check_trees_are_typed();
#run check_end_of_one_of_two();
#run check_trees_stay_valid();

main :: () {
    print("ok\n");
}

// test.interpreter_only: true
