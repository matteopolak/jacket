// Builds the programs under `target/` and logs every message in the order it arrives. What the
// message page promises about that order is checked here; `message_order.rs` runs this several
// times and under several thread settings and compares the logs.
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
//
// Promises relied on (docs/spec/compile-time/messages.md, "Message order", "Phase messages",
// "Completion", "Type checking completion", "Code added during compilation", "Ending interception";
// workspaces.md, "Workspace completion"):
// - an item is delivered after what it refers to: its file, its struct types, the headers of the
//   procedures it calls;
// - a body's header is delivered with it or before it;
// - each item is delivered once;
// - phases come in the order of the phase enum's steps;
// - code a metaprogram adds is reported before COMPLETE, and TYPECHECKED_ALL_WE_CAN again after it;
// - COMPLETE is the last message of its workspace, also when the build fails;
// - messages name their workspace, and ending interception drops what is waiting.
#import "Basic";
#import "Compiler";
#import "String";

// What one workspace has delivered so far.
Watched :: struct {
    name: string;
    workspace: Workspace;
    files: [..] *Message_File;
    // Every node delivered as a header, body, struct or declaration of the target's own code.
    delivered: [..] *Code_Node;
    phases: [..] Message_Phase.Phase;
    // The lines of this workspace's messages. How the messages of two workspaces interleave is not
    // promised, so each has its own log.
    log: String_Builder;
    complete: bool;
    error_code: type_of(Message_Complete.error_code);
}

watched: [..] Watched;
// The logs of the workspaces that have been reported.
report: String_Builder;
scratch: string;

watch :: (name: string, file: string, output: type_of(Build_Options.output_type) = .NO_OUTPUT, custom_link := false) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = output;
    options.use_custom_link_command = custom_link;

    if output != .NO_OUTPUT {
        options.output_path = scratch;
        options.intermediate_path = tprint("%/%-objects", scratch, name);
        options.output_executable_name = name;
    }

    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%target/%", #filepath, file), w);
    array_add(*watched, .{ name = name, workspace = w });

    return w;
}

entry :: (workspace: Workspace) -> *Watched {
    for *watched if it.workspace == workspace return it;

    assert(false, "a message of a workspace that is not intercepted");

    return null;
}

// Whether the node is from the target's files or from a string the metaprogram added.
ours :: (node: *Code_Node) -> bool {
    load := node.enclosing_load;

    if !load return false;

    return load.from_a_string || begins_with(load.fully_pathed_filename, tprint("%target/", #filepath));
}

base_name :: (path: string) -> string {
    found, _, tail := split_from_right(path, #char "/");

    return ifx found then tail else path;
}

delivered :: (state: *Watched, node: *Code_Node) -> bool {
    for state.delivered if it == node return true;

    return false;
}

// Records a node, checking that it is new and that its file has been announced.
deliver :: (state: *Watched, node: *Code_Node, name: string) {
    assert(!delivered(state, node), "%: `%` is delivered twice", state.name, name);

    load := node.enclosing_load;

    if !load.from_a_string {
        seen := false;

        for state.files if it == load seen = true;

        assert(seen, "%: `%` is delivered before the FILE message of %", state.name, name, base_name(load.fully_pathed_filename));
    }

    array_add(*state.delivered, node);
}

// The headers of the target's procedures that `body` calls have been delivered.
check_callees :: (state: *Watched, body: Typechecked(Code_Procedure_Body)) {
    for body.subexpressions {
        if it.kind != .PROCEDURE_CALL continue;

        target := (cast(*Code_Procedure_Call) it).resolved_procedure_expression;

        if !target || target.kind != .PROCEDURE_HEADER continue;

        header := cast(*Code_Procedure_Header) target;

        if !ours(header) || header.procedure_flags & .MACRO continue;

        assert(delivered(state, header), "%: the body of `%` is delivered before the header of `%`, which it calls", state.name, body.expression.header.name, header.name);
    }
}

typechecked_line :: (state: *Watched, message: *Message_Typechecked) {
    names: String_Builder;

    for message.declarations {
        if !ours(it.expression) continue;

        deliver(state, it.expression, it.expression.name);
        print_to_builder(*names, " declaration %", it.expression.name);
    }

    for message.structs {
        if !ours(it.expression) continue;

        deliver(state, it.expression, it.expression.defined_type.name);
        print_to_builder(*names, " struct %", it.expression.defined_type.name);
    }

    for message.procedure_headers {
        if !ours(it.expression) continue;

        deliver(state, it.expression, it.expression.name);
        print_to_builder(*names, " header %", it.expression.name);
    }

    for message.procedure_bodies {
        if !ours(it.expression) continue;

        name := it.expression.header.name;

        deliver(state, it.expression, name);
        assert(delivered(state, it.expression.header), "%: the body of `%` is delivered before its header", state.name, name);
        check_callees(state, it);
        print_to_builder(*names, " body %", name);
    }

    text := builder_to_string(*names);

    if text.count print_to_builder(*state.log, "TYPECHECKED%\n", text);
}

// Takes messages until every watched workspace has completed. `on_phase` may add code.
run_messages :: () {
    remaining := 0;

    for watched if !it.complete remaining += 1;

    while remaining {
        message := compiler_wait_for_message();
        state := entry(message.workspace);

        assert(!state.complete, "%: a % message follows COMPLETE", state.name, message.kind);

        if message.kind == {
            case .FILE;
                file := cast(*Message_File) message;

                for state.files assert(it.fully_pathed_filename != file.fully_pathed_filename || file.from_a_string, "%: two FILE messages for %", state.name, file.fully_pathed_filename);

                array_add(*state.files, file);

                if !file.from_a_string print_to_builder(*state.log, "FILE %\n", base_name(file.fully_pathed_filename));
            case .IMPORT;
                print_to_builder(*state.log, "IMPORT %\n", (cast(*Message_Import) message).module_name);
            case .PHASE;
                phase := cast(*Message_Phase) message;

                array_add(*state.phases, phase.phase);
                print_to_builder(*state.log, "PHASE % waiting %\n", phase.phase, phase.num_items_waiting_to_typecheck);

                if phase.phase == .TYPECHECKED_ALL_WE_CAN && state.name == "main" {
                    checks := 0;

                    for state.phases if it == .TYPECHECKED_ALL_WE_CAN checks += 1;

                    // The first time, fill the placeholder; the second, add more code with a note.
                    if checks == 1 add_build_string("LATE :: 4;", state.workspace);
                    if checks == 2 add_build_string("added :: () -> int { return start() + 1; } @command\n", state.workspace);
                }

                if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND compiler_custom_link_command_is_complete(state.workspace);
            case .TYPECHECKED;
                typechecked_line(state, cast(*Message_Typechecked) message);
            case .COMPLETE;
                state.complete = true;
                state.error_code = (cast(*Message_Complete) message).error_code;
                remaining -= 1;
                print_to_builder(*state.log, "COMPLETE %\n", state.error_code);
            case;
        }
    }
}

// The phases of a workspace in the order of the build's steps, with repeats of one step left out: how
// often a step is reported is not promised.
steps_of :: (state: Watched) -> string {
    builder: String_Builder;
    previous := -1;

    for state.phases {
        step := cast(s64) it;

        if step == previous continue;

        previous = step;

        print_to_builder(*builder, "% ", it);
    }

    return builder_to_string(*builder);
}

// Checks how each watched workspace ended, ends its interception and moves its log into the report,
// in the order the workspaces were watched.
finish :: (steps: string, error_code: type_of(Message_Complete.error_code) = .NONE) {
    for *watched {
        assert(it.complete && it.error_code == error_code, "%: ended with %", it.name, it.error_code);

        got := steps_of(it);

        if steps.count assert(got == steps, "%: phases %", it.name, got);

        compiler_end_intercept(it.workspace);

        text := builder_to_string(*it.log);

        print_to_builder(*report, "== %\n%", it.name, text);
    }

    array_resize(*watched, 0);
}

CHECKED :: "ALL_SOURCE_CODE_PARSED TYPECHECKED_ALL_WE_CAN ALL_TARGET_CODE_BUILT ";
WRITTEN :: "ALL_SOURCE_CODE_PARSED TYPECHECKED_ALL_WE_CAN ALL_TARGET_CODE_BUILT PRE_WRITE_EXECUTABLE POST_WRITE_EXECUTABLE ";
LINKED :: "ALL_SOURCE_CODE_PARSED TYPECHECKED_ALL_WE_CAN ALL_TARGET_CODE_BUILT PRE_WRITE_EXECUTABLE READY_FOR_CUSTOM_LINK_COMMAND POST_WRITE_EXECUTABLE ";

// Code added while a message was handled was reported, and then TYPECHECKED_ALL_WE_CAN again.
check_added :: (state: Watched) {
    text := builder_to_string(*state.log);
    added := find_index_from_left(text, "body added");
    again := find_index_from_right(text, "PHASE TYPECHECKED_ALL_WE_CAN");

    assert(find_index_from_left(text, "declaration LATE") >= 0, "the added constant is reported");
    assert(added >= 0 && again > added, "added code is reported, then the phase again");
}

build :: () {
    set_build_options_dc(.{ do_output = false });
    arguments := get_build_options().compile_time_command_line;

    assert(arguments.count == 1, "pass the folder for what is written: `- <folder>`");
    scratch = arguments[0];

    // Two workspaces at once: their messages arrive in one loop and do not get mixed up.
    watch("main", "main.jai");
    watch("second", "second.jai");
    run_messages();
    check_added(watched[0]);
    finish(CHECKED);

    // A failed build, then one that writes an executable and one with a custom link command.
    broken := watch("broken", "broken.jai");

    run_messages();
    compiler_set_workspace_status(.OK, broken);
    // Which phases a failed build reaches is not promised.
    finish("", .COMPILATION_FAILED);

    watch("written", "second.jai", .EXECUTABLE);
    run_messages();
    finish(WRITTEN);
    watch("linked", "second.jai", .EXECUTABLE, true);
    run_messages();
    finish(LINKED);

    // Ending interception early: nothing waiting is delivered, and the loop sees the next workspace only.
    early := watch("early", "main.jai");
    first := compiler_wait_for_message();

    assert(first.workspace == early && first.kind != .COMPLETE);
    compiler_end_intercept(early);
    add_build_string("LATE :: 4;", early);
    array_resize(*watched, 0);
    watch("after", "second.jai");
    run_messages();
    finish(CHECKED);

    write_string(builder_to_string(*report));
}

#run build();

main :: () {}
