// A Debug Adapter Protocol client over `rpc`, for `jacket debug`. No UI dependency: the program calls
// `poll` from a timer, reads the state, and takes the output with `take_output`. Nothing waits.
//
// A session goes `STARTING` (initialize sent), `BUILDING` (launch sent: the adapter builds the program),
// `RUNNING` or `STOPPED`, then `ENDING` and back to `IDLE`, with `ended` saying how it went.
#import "Basic";
#import "String";
#import "Extensions/Json";
Rpc :: #import,dir "../rpc";

Phase :: enum {
    IDLE;
    STARTING;
    BUILDING;
    RUNNING;
    STOPPED;
    ENDING;
}

Source_Breakpoints :: struct {
    path: string;
    lines: [..] int; // counted from 1, in the text the program was built from
    conditions: [..] string; // by line; empty for a breakpoint that always stops
    verified: [..] bool; // by line, as the adapter last said
    answered: bool;
}

Thread_Info :: struct {
    id: int;
    name: string;
}

Frame :: struct {
    id: int;
    name: string;
    path: string; // empty when there is no source
    line: int; // counted from 1
}

// One row of the variables: a scope, or a value with its members once it was opened.
Variable :: struct {
    name: string;
    value: string;
    type_name: string;
    path: string; // the names from the scope down, which stays the same from one stop to the next
    reference: int; // what `variables` takes to list the members; 0 for none
    indexed: int; // how many elements, for an array listed in pages
    loaded: int; // how many of `indexed` have been listed
    scope: bool;
    open: bool;
    fetched: bool; // its members were listed
    asked: bool; // a request for members is on its way
    more: bool; // a row that lists the next page of `parent`
    parent: int; // the index of the parent in `variables`; -1 for a scope
    children: [..] int;
}

// An expression that is evaluated in the selected frame at every stop.
Watch :: struct {
    expression: string;
    value: string; // what it last gave, or why it could not be evaluated; empty before the first stop
    node: int = -1; // the variable holding its members, for a value that has some; -1 for none
}

Pending :: struct {
    seq: int;
    command: string;
    epoch: int; // the stop it was asked at
    node: int; // the variable asked about
    path: string; // a file, for `setBreakpoints`
    text: string; // an expression, for `evaluate`
}

Client :: struct {
    #as using stream: Rpc.Stream;
    phase: Phase;
    seq: int;
    epoch: int; // bumped whenever what was listed means nothing any more
    pending: [..] Pending;
    breakpoints: [..] Source_Breakpoints;
    launch: string; // the launch request's arguments, as JSON
    configured: bool; // breakpoints are sent as they change from here on
    threads: [..] Thread_Info;
    thread: int; // the thread whose stack is shown
    frames: [..] Frame;
    frame: int; // the index of the selected frame; -1 for none
    variables: [..] Variable;
    scopes: [..] int;
    opened: [..] string; // the paths of the open variables, opened again at the next stop
    first_scope_closed: bool; // the locals were closed by hand
    ran: bool; // the program has stopped at least once in this session
    watches: [..] Watch;
    hover: Watch; // the expression last asked about for a popup, and its value in the selected frame
    stop_reason: string;
    exit_code: int;
    exited: bool;
    ended: string; // why the last session ended; empty while one runs
    failed_to_start: bool;
    output: [..] u8; // not yet taken
    revision: int; // bumped by every change but output
    deadline: int; // when `ENDING` or `STARTING` gives up, in milliseconds
}

// How long `initialize` and `disconnect` may take.
ANSWER_MILLISECONDS :: 15000;
END_MILLISECONDS :: 3000;

// Elements of an array listed in one go.
PAGE :: 100;

// The most frames of one stack.
MOST_FRAMES :: 200;

active :: (client: *Client) -> bool {
    return client.phase != .IDLE;
}

// Start `command` in `directory` and launch with `launch` (the JSON of the arguments). Returns false, with
// `ended` saying why, when the command cannot be started. The breakpoints set before stay.
start :: (client: *Client, command: [] string, directory: string, launch: string) -> bool {
    stop_now(client, "");
    clear_output(client);

    if !Rpc.start(client, command, directory) {
        client.ended = copy_string(tprint("Cannot start `%`: is it installed and on PATH?", command[0]));
        client.failed_to_start = true;
        client.revision += 1;

        return false;
    }

    client.failed_to_start = false;
    client.exited = false;
    client.launch = copy_string(launch);
    client.ran = false;
    client.phase = .STARTING;
    client.deadline = now_milliseconds() + ANSWER_MILLISECONDS;
    client.revision += 1;
    request(client, "initialize", "{\"clientID\":\"jacket-editor\",\"adapterID\":\"jacket\",\"linesStartAt1\":true,\"columnsStartAt1\":true,\"pathFormat\":\"path\",\"supportsVariablePaging\":true,\"supportsRunInTerminalRequest\":false}");

    return true;
}

// Keep the breakpoints of `path` (lines from 1) and send them when the program is running. A line with a
// condition, by the same index, stops only when the condition holds.
set_breakpoints :: (client: *Client, path: string, lines: [] int, conditions: [] string = .[]) {
    entry: *Source_Breakpoints;

    for *client.breakpoints if it.path == path entry = it;

    if !entry {
        if !lines.count return;

        entry = array_add(*client.breakpoints);
        entry.path = copy_string(path);
    }

    array_reset(*entry.lines);
    array_reset(*entry.verified);
    for entry.conditions free(it);

    array_reset(*entry.conditions);
    entry.answered = false;

    for lines {
        array_add(*entry.lines, it);
        array_add(*entry.conditions, ifx it_index < conditions.count && conditions[it_index].count then copy_string(conditions[it_index]) else "");
    }

    client.revision += 1;

    if client.configured send_breakpoints(client, entry);
}

// Whether the adapter placed the breakpoint of `path` on `line` (from 1). True until it has answered.
verified :: (client: *Client, path: string, line: int) -> bool {
    for client.breakpoints {
        if it.path != path || !it.answered continue;

        for found: it.lines if found == line return it_index < it.verified.count && it.verified[it_index];
    }

    return true;
}

resume :: (client: *Client) {
    run_request(client, "continue");
}

step_over :: (client: *Client) {
    run_request(client, "next");
}

step_in :: (client: *Client) {
    run_request(client, "stepIn");
}

step_out :: (client: *Client) {
    run_request(client, "stepOut");
}

pause :: (client: *Client) {
    if client.phase != .RUNNING return;

    id := ifx client.thread then client.thread else 1;

    request(client, "pause", tprint("{\"threadId\":%}", id));
}

// End the session: the program is killed. Before the program exists the adapter is just killed.
stop :: (client: *Client) {
    if client.phase == {
        case .IDLE;
        case .STARTING; #through;
        case .BUILDING;
            stop_now(client, "Stopped");
        case .ENDING;
        case;
            end_session(client);
    }
}

// Show the stack of this thread.
select_thread :: (client: *Client, id: int) {
    if client.phase != .STOPPED || id == client.thread return;

    client.thread = id;
    client.epoch += 1;
    clear_frames(client);
    request_stack(client);
}

select_frame :: (client: *Client, index: int) {
    if client.phase != .STOPPED || index < 0 || index >= client.frames.count return;

    client.frame = index;
    client.epoch += 1;
    set_hover(client, "", "");
    clear_variables(client);
    client.revision += 1;
    request(client, "scopes", tprint("{\"frameId\":%}", client.frames[index].id));
    for client.watches evaluate_watch(client, it_index);
}

// Writes `value`, an expression of the selected frame, into a variable or member. The debugger
// reads it: a value it cannot take is said in the console.
set_value :: (client: *Client, node: int, value: string) {
    if client.phase != .STOPPED || node < 0 || node >= client.variables.count return;

    variable := client.variables[node];

    if variable.scope || variable.more || variable.parent < 0 return;

    of := client.variables[variable.parent].reference;

    request(client, "setVariable", tprint("{\"variablesReference\":%,\"name\":%,\"value\":%}", of, Rpc.quote(variable.name), Rpc.quote(value)), node = node);
}

// Open or close a variable, listing its members the first time.
toggle :: (client: *Client, node: int) {
    if node < 0 || node >= client.variables.count return;

    variable := *client.variables[node];

    if variable.more {
        request_members(client, variable.parent);
        return;
    }

    if !variable.reference return;

    variable.open = !variable.open;
    remember(client, variable.path, variable.open);

    if client.scopes.count && node == client.scopes[0] client.first_scope_closed = !variable.open;

    client.revision += 1;

    if variable.open && !variable.fetched request_members(client, node);
}

// Evaluate `expression` at every stop from now on. One that is already watched is not added again.
add_watch :: (client: *Client, expression: string) {
    if !expression.count return;

    for client.watches if it.expression == expression return;

    array_add(*client.watches, .{ expression = copy_string(expression) });
    client.revision += 1;

    if client.phase == .STOPPED evaluate_watch(client, client.watches.count - 1);
}

remove_watch :: (client: *Client, index: int) {
    if index < 0 || index >= client.watches.count return;

    free(client.watches[index].expression);
    free(client.watches[index].value);
    array_ordered_remove_by_index(*client.watches, index);
    client.revision += 1;
}

// Ask what `expression` is in the selected frame, for a popup. `hover` takes it when the answer comes.
evaluate_hover :: (client: *Client, expression: string) {
    if client.phase != .STOPPED || client.frame < 0 || !expression.count return;

    frame := client.frames[client.frame].id;

    request(client, "evaluate", tprint("{\"expression\":%,\"context\":\"hover\",\"frameId\":%}", Rpc.quote(expression), frame), path = "hover", text = expression);
}

// Run a line of the debug console in the selected frame.
evaluate :: (client: *Client, text: string) {
    if !text.count return;

    say(client, tprint("> %\n", text));

    if client.phase != .STOPPED {
        say(client, "The program is not stopped.\n");
        return;
    }

    frame := "";

    if client.frame >= 0 frame = tprint(",\"frameId\":%", client.frames[client.frame].id);

    request(client, "evaluate", tprint("{\"expression\":%,\"context\":\"repl\"%}", Rpc.quote(text), frame), text = text);
}

// The output that arrived since the last call, in temporary storage, and a new line.
take_output :: (client: *Client) -> string {
    text := copy_string(string.{ client.output.count, client.output.data },, temp);

    array_reset_keeping_memory(*client.output);

    return text;
}

// Read what the adapter sent and act on it, and time out a request that was never answered.
poll :: (client: *Client) {
    if client.phase == .IDLE return;

    Rpc.poll(client);

    for 0..255 {
        if client.phase == .IDLE return;

        body := Rpc.take_frame(client);

        if !body.count break;

        message, error := from_json(Json_Value, body);

        if error.kind == .NONE receive(client, *message);
        else client.failed = true;

        free_json(*message);
        free(body);
    }

    if client.phase == .IDLE return;

    if client.failed || (client.closed && !client.input.count) || (client.closed && !Rpc.alive(client)) {
        lost(client);
        return;
    }

    if client.phase != .STARTING && client.phase != .ENDING return;

    if now_milliseconds() < client.deadline return;

    if client.phase == .STARTING {
        if client.errors.count say(client, tprint("%\n", client.errors));

        stop_now(client, "The debugger did not answer");
    } else stop_now(client, end_text(client));
}

// Release everything, ending a session first, and leave the client as new. It may wait a moment for the
// program to be killed: call it when the window is gone.
shutdown :: (client: *Client) {
    if client.phase == .RUNNING || client.phase == .STOPPED end_session(client);

    if client.phase == .ENDING for 0..199 {
        poll(client);

        if client.phase == .IDLE break;

        sleep_milliseconds(10);
    }

    stop_now(client, "");
    clear_breakpoints(client);
    array_free(client.breakpoints);
    free(client.ended);
    array_free(client.output);
    for client.opened free(it);

    array_free(client.opened);
    while client.watches.count remove_watch(client, 0);

    array_free(client.watches);

    // Counters go on, so that a reader sees the change.
    revision, epoch := client.revision, client.epoch;

    client.* = .{};
    client.revision = revision + 1;
    client.epoch = epoch + 1;
}

// Forget every breakpoint.
clear_breakpoints :: (client: *Client) {
    for *client.breakpoints {
        free(it.path);
        array_free(it.lines);
        array_free(it.verified);
        for condition: it.conditions free(condition);

        array_free(it.conditions);
    }

    array_reset_keeping_memory(*client.breakpoints);
}

#scope_file

evaluate_watch :: (client: *Client, index: int) {
    if client.frame < 0 || client.frame >= client.frames.count return;

    expression := client.watches[index].expression;
    frame := client.frames[client.frame].id;

    request(client, "evaluate", tprint("{\"expression\":%,\"context\":\"watch\",\"frameId\":%}", Rpc.quote(expression), frame), path = "watch", text = expression);
}

// What lldb-dap writes to the console about itself before the program is under way, which says nothing
// about the program.
STARTUP_LINES :: string.["To get started with the debug console", "For more information visit https://lldb.llvm.org", "Running preRunCommands:", "(lldb) ", "Breakpoint ", "Executable binary set to ", "Attached to process "];

// `text` without the lines that start as one of `STARTUP_LINES` does, in temporary storage.
without_startup_lines :: (text: string) -> string {
    kept: [..] u8;

    kept.allocator = temp;
    from := 0;

    while from < text.count {
        end := find_index_from_left(text, #char "\n", from);
        end = ifx end < 0 then text.count else end + 1;
        line := slice(text, from, end - from);

        from = end;
        noise := false;

        for STARTUP_LINES if starts_with(line, it) noise = true;

        if !noise for line array_add(*kept, it);
    }

    return .{ kept.count, kept.data };
}

set_hover :: (client: *Client, expression: string, value: string) {
    free(client.hover.expression);
    free(client.hover.value);
    client.hover.expression = ifx expression.count then copy_string(expression) else "";
    client.hover.value = ifx value.count then copy_string(value) else "";
    client.revision += 1;
}

set_watch_value :: (client: *Client, expression: string, value: string) {
    for *client.watches {
        if it.expression != expression continue;

        free(it.value);
        it.value = ifx value.count then copy_string(value) else "";
        client.revision += 1;
    }
}

now_milliseconds :: () -> int {
    return to_milliseconds(current_time_monotonic());
}

request :: (client: *Client, command: string, arguments: string, node: int = -1, path: string = "", text: string = "") {
    client.seq += 1;
    array_add(*client.pending, .{ seq = client.seq, command = copy_string(command), epoch = client.epoch, node = node, path = copy_string(path), text = copy_string(text) });
    Rpc.write(client, tprint("{\"seq\":%,\"type\":\"request\",\"command\":%,\"arguments\":%}", client.seq, Rpc.quote(command), arguments));
}

free_pending :: (pending: *Pending) {
    free(pending.command);
    free(pending.path);
    free(pending.text);
}

say :: (client: *Client, text: string) {
    for text array_add(*client.output, it);

    // Output that nobody takes is not kept for ever: the oldest goes first, a quarter of it at a
    // time so that a flood is not moved along for every message.
    if client.output.count > MOST_OUTPUT Rpc.drop_front(*client.output, client.output.count - MOST_OUTPUT / 4 * 3);

    client.revision += 1;
}

MOST_OUTPUT :: 1024 * 1024;

clear_output :: (client: *Client) {
    array_reset_keeping_memory(*client.output);
}

clear_variables :: (client: *Client) {
    for *client.variables {
        free(it.name);
        free(it.value);
        free(it.type_name);
        free(it.path);
        array_free(it.children);
    }

    array_reset(*client.variables);
    array_reset(*client.scopes);

    for *client.watches it.node = -1;
}

clear_frames :: (client: *Client) {
    for client.frames {
        free(it.name);
        free(it.path);
    }

    array_reset(*client.frames);
    set_hover(client, "", "");
    client.frame = -1;
    clear_variables(client);
    client.revision += 1;
}

clear_threads :: (client: *Client) {
    for client.threads free(it.name);

    array_reset(*client.threads);
}

// Kill the adapter and forget the session; `why` is what `ended` says.
stop_now :: (client: *Client, why: string) {
    for *client.pending free_pending(it);

    array_reset(*client.pending);
    clear_frames(client);
    clear_threads(client);
    for client.watches set_watch_value(client, it.expression, "");

    free(client.launch);
    free(client.stop_reason);
    free(client.ended);
    client.launch = "";
    client.stop_reason = "";
    client.ended = ifx why.count then copy_string(why) else "";
    client.phase = .IDLE;
    client.configured = false;
    client.thread = 0;
    client.epoch += 1;
    client.seq = 0;
    client.revision += 1;

    for *client.breakpoints {
        array_reset(*it.verified);
        it.answered = false;
    }

    Rpc.stop(client);
}

// Say what happened when the adapter went away without saying goodbye.
lost :: (client: *Client) {
    if client.phase == .ENDING {
        stop_now(client, end_text(client));
        return;
    }

    errors := trim(string.{ client.errors.count, client.errors.data });
    why := "The debugger ended unexpectedly";

    if errors.count {
        say(client, tprint("%\n", errors));
        why = "The debugger ended unexpectedly: see the debug console";
    }

    stop_now(client, why);
}

end_text :: (client: *Client) -> string {
    if client.exited return tprint("The program exited with code %", client.exit_code);

    return "Debugging ended";
}

end_session :: (client: *Client) {
    client.phase = .ENDING;
    client.deadline = now_milliseconds() + END_MILLISECONDS;
    client.epoch += 1;
    clear_frames(client);
    request(client, "disconnect", "{\"terminateDebuggee\":true}");
}

run_request :: (client: *Client, command: string) {
    if client.phase != .STOPPED return;

    request(client, command, tprint("{\"threadId\":%}", client.thread));
    resumed(client);
}

resumed :: (client: *Client) {
    client.phase = .RUNNING;
    client.epoch += 1;
    free(client.stop_reason);
    client.stop_reason = "";
    clear_frames(client);
}

request_stack :: (client: *Client) {
    request(client, "stackTrace", tprint("{\"threadId\":%,\"startFrame\":0,\"levels\":%}", client.thread, MOST_FRAMES));
}

request_members :: (client: *Client, node: int) {
    if node < 0 || node >= client.variables.count return;

    variable := *client.variables[node];

    if variable.asked || !variable.reference return;

    variable.asked = true;
    paging := "";

    if variable.indexed > PAGE paging = tprint(",\"start\":%,\"count\":%", variable.loaded, PAGE);

    request(client, "variables", tprint("{\"variablesReference\":%%}", variable.reference, paging), node = node);
}

remember :: (client: *Client, path: string, open: bool) {
    for client.opened {
        if it != path continue;

        if !open {
            free(it);
            array_unordered_remove_by_index(*client.opened, it_index);
        }

        return;
    }

    if open array_add(*client.opened, copy_string(path));
}

was_open :: (client: *Client, path: string) -> bool {
    for client.opened if it == path return true;

    return false;
}

send_breakpoints :: (client: *Client, entry: *Source_Breakpoints) {
    lines: String_Builder;

    lines.allocator = temp;

    for entry.lines {
        if it_index append(*lines, ",");

        print_to_builder(*lines, "{\"line\":%", it);

        condition := entry.conditions[it_index];

        if condition.count print_to_builder(*lines, ",\"condition\":%", Rpc.quote(condition));

        append(*lines, "}");
    }

    request(client, "setBreakpoints", tprint("{\"source\":{\"path\":%},\"breakpoints\":[%]}", Rpc.quote(entry.path), builder_to_string(*lines,, temp)), path = entry.path);
}

receive :: (client: *Client, message: *Json_Value) {
    kind := Rpc.text(Rpc.get(message, "type"));

    if kind == "event" {
        event(client, Rpc.text(Rpc.get(message, "event")), Rpc.get(message, "body"));
    } else if kind == "response" {
        response(client, message);
    } else if kind == "request" {
        // Nothing this client offers can be asked of it.
        client.seq += 1;
        Rpc.write(client, tprint("{\"seq\":%,\"type\":\"response\",\"request_seq\":%,\"success\":false,\"command\":%,\"message\":\"not supported\"}", client.seq, Rpc.number(Rpc.get(message, "seq")), Rpc.quote(Rpc.text(Rpc.get(message, "command")))));
    }
}

event :: (client: *Client, name: string, body: *Json_Value) {
    if name == {
        case "initialized";
            if client.phase != .BUILDING && client.phase != .STARTING return;

            client.configured = true;

            for *client.breakpoints if it.lines.count send_breakpoints(client, it);

            request(client, "configurationDone", "{}");
            client.phase = .RUNNING;
            client.revision += 1;
        case "stopped";
            if client.phase == .ENDING return;

            client.phase = .STOPPED;
            client.ran = true;
            client.epoch += 1;
            clear_frames(client);
            free(client.stop_reason);
            said := Rpc.text(Rpc.get(body, "reason"));
            why := said;
            description := Rpc.text(Rpc.get(body, "description"));

            // An exception's reason says little; its description says which.
            if why == "exception" && description.count why = description;

            client.stop_reason = copy_string(why);

            id := Rpc.number(Rpc.get(body, "threadId"));

            if id client.thread = id;

            // A failed check says what it was.
            message := Rpc.text(Rpc.get(body, "text"));

            if said == "exception" && message.count say(client, tprint("%\n", message));

            client.revision += 1;
            request(client, "threads", "{}");
            request_stack(client);
        case "continued";
            if client.phase == .STOPPED resumed(client);
        case "output";
            category := Rpc.text(Rpc.get(body, "category"));
            text := Rpc.text(Rpc.get(body, "output"));

            if category == "telemetry" return;

            if category == "console" && !client.ran say(client, without_startup_lines(text));
            else say(client, text);
        case "exited";
            client.exit_code = Rpc.number(Rpc.get(body, "exitCode"));
            client.exited = true;
        case "terminated";
            if client.phase != .ENDING end_session(client);
        case "breakpoint";
            breakpoint_changed(client, Rpc.get(body, "breakpoint"));
    }
}

// The adapter changed its mind about one breakpoint, as when a library is loaded.
breakpoint_changed :: (client: *Client, breakpoint: *Json_Value) {
    path := Rpc.text(Rpc.get(Rpc.get(breakpoint, "source"), "path"));
    line := Rpc.number(Rpc.get(breakpoint, "line"));

    for *client.breakpoints {
        if it.path != path continue;

        for found, index: it.lines {
            if found != line || index >= it.verified.count continue;

            it.verified[index] = Rpc.flag(Rpc.get(breakpoint, "verified"));
            client.revision += 1;
        }
    }
}

// The message of a failed response, which editors show to the user.
reason :: (message: *Json_Value) -> string {
    format := Rpc.text(Rpc.get(Rpc.get(Rpc.get(message, "body"), "error"), "format"));

    if format.count return format;

    short := Rpc.text(Rpc.get(message, "message"));

    return ifx short.count then short else "the debugger refused the request";
}

response :: (client: *Client, message: *Json_Value) {
    seq := Rpc.number(Rpc.get(message, "request_seq"));
    found := -1;

    for client.pending if it.seq == seq found = it_index;

    if found < 0 return;

    pending := client.pending[found];

    array_ordered_remove_by_index(*client.pending, found);

    defer free_pending(*pending);

    body := Rpc.get(message, "body");
    ok := Rpc.flag(Rpc.get(message, "success"));
    stale := pending.epoch != client.epoch;
    command := pending.command;

    if command == {
        case "initialize";
            if !ok {
                say(client, tprint("%\n", reason(message)));
                stop_now(client, "The debugger could not start: see the debug console");
                return;
            }

            client.phase = .BUILDING;
            client.revision += 1;
            request(client, "launch", client.launch);
        case "launch";
            if !ok {
                say(client, tprint("%\n", reason(message)));
                stop_now(client, tprint("Cannot debug: %", first_line(reason(message))));
            }
        case "setBreakpoints";
            if !ok {
                say(client, tprint("%\n", reason(message)));
                refused(client, pending.path);
                return;
            }

            placed(client, pending.path, Rpc.get(body, "breakpoints"));
        case "configurationDone";
            if !ok say(client, tprint("%\n", reason(message)));
        case "threads";
            if stale return;

            if !ok {
                say(client, tprint("%\n", reason(message)));
                return;
            }

            clear_threads(client);

            list := Rpc.get(body, "threads");

            if list for list.items {
                array_add(*client.threads, .{ Rpc.number(Rpc.get(*it, "id")), copy_string(Rpc.text(Rpc.get(*it, "name"))) });
            }

            client.revision += 1;
        case "stackTrace";
            if stale return;

            if !ok {
                say(client, tprint("%\n", reason(message)));
                return;
            }

            list_frames(client, Rpc.get(body, "stackFrames"));
        case "scopes";
            if stale return;

            if !ok {
                say(client, tprint("%\n", reason(message)));
                return;
            }

            list_scopes(client, Rpc.get(body, "scopes"));
        case "variables";
            if stale return;

            list_members(client, pending.node, ok, Rpc.get(body, "variables"), reason(message));
        case "setVariable";
            if stale return;

            if !ok {
                say(client, tprint("%: %\n", client.variables[pending.node].name, first_line(reason(message))));
                return;
            }

            // Other rows and watches may show the same memory: all of them are read again.
            select_frame(client, client.frame);
        case "evaluate";
            if pending.path == "hover" {
                // What cannot be evaluated has no popup.
                if !stale && ok set_hover(client, pending.text, Rpc.text(Rpc.get(body, "result")));

                return;
            }

            if pending.path == "watch" {
                if !stale {
                    set_watch_value(client, pending.text, ifx ok then Rpc.text(Rpc.get(body, "result")) else first_line(reason(message)));

                    if ok list_watch(client, pending.text, body);
                }

                return;
            }

            if !ok {
                say(client, tprint("%\n", reason(message)));
                return;
            }

            result := Rpc.text(Rpc.get(body, "result"));

            say(client, tprint("%\n", result));
        case "continue"; #through;
        case "next"; #through;
        case "stepIn"; #through;
        case "stepOut"; #through;
        case "pause";
            if ok return;

            say(client, tprint("% failed: %\n", command, reason(message)));

            // A step the adapter refused leaves the program where it was.
            if command != "pause" && client.phase == .RUNNING {
                client.phase = .STOPPED;
                client.epoch += 1;
                request_stack(client);
            }
        case "disconnect";
            stop_now(client, end_text(client));
    }
}

first_line :: (text: string) -> string {
    end := find_index_from_left(text, "\n");

    return ifx end < 0 then text else slice(text, 0, end);
}

// The adapter refused the breakpoints of `path`: none of them is placed.
refused :: (client: *Client, path: string) {
    for *client.breakpoints {
        if it.path != path continue;

        array_reset(*it.verified);
        it.answered = true;
        client.revision += 1;
    }
}

placed :: (client: *Client, path: string, list: *Json_Value) {
    if !list return;

    for *client.breakpoints {
        if it.path != path continue;

        array_reset(*it.verified);
        it.answered = true;

        for *breakpoint: list.items array_add(*it.verified, Rpc.flag(Rpc.get(breakpoint, "verified")));

        client.revision += 1;
    }
}

list_frames :: (client: *Client, list: *Json_Value) {
    clear_frames(client);

    if list for *frame: list.items {
        source := Rpc.get(frame, "source");
        // A source the adapter makes up (disassembly) is not a file.
        path := ifx Rpc.number(Rpc.get(source, "sourceReference")) then "" else Rpc.text(Rpc.get(source, "path"));

        array_add(*client.frames, .{ Rpc.number(Rpc.get(frame, "id")), copy_string(Rpc.text(Rpc.get(frame, "name"))), copy_string(path), Rpc.number(Rpc.get(frame, "line")) });
    }

    client.revision += 1;

    // The top frame is often inside the runtime: start at the first one with a source file.
    for client.frames if it.path.count {
        select_frame(client, it_index);
        return;
    }

    select_frame(client, 0);
}

// The variable that holds the members of the watched `expression`, for a value that has any.
list_watch :: (client: *Client, expression: string, value: *Json_Value) {
    reference := Rpc.number(Rpc.get(value, "variablesReference"));

    if !reference return;

    for *client.watches {
        if it.expression != expression || it.node >= 0 continue;

        node: Variable;

        node.name = copy_string(expression);
        node.value = copy_string(Rpc.text(Rpc.get(value, "result")));
        node.type_name = copy_string(Rpc.text(Rpc.get(value, "type")));
        node.path = copy_string(tprint("watch/%", expression));
        node.reference = reference;
        node.indexed = Rpc.number(Rpc.get(value, "indexedVariables"));
        node.parent = -1;
        node.open = was_open(client, node.path);

        it.node = client.variables.count;
        array_add(*client.variables, node);
        client.revision += 1;

        if node.open request_members(client, it.node);
    }
}

list_scopes :: (client: *Client, list: *Json_Value) {
    if list for *scope: list.items {
        hint := Rpc.text(Rpc.get(scope, "presentationHint"));

        // Registers are not Jai values.
        if hint == "registers" continue;

        node: Variable;

        node.name = copy_string(Rpc.text(Rpc.get(scope, "name")));
        node.path = copy_string(node.name);
        node.value = copy_string("");
        node.type_name = copy_string("");
        node.reference = Rpc.number(Rpc.get(scope, "variablesReference"));
        node.scope = true;
        node.parent = -1;
        // The first scope holds the locals and starts open; others are opened by hand.
        node.open = (!client.scopes.count && !client.first_scope_closed) || was_open(client, node.path);

        if Rpc.flag(Rpc.get(scope, "expensive")) && !was_open(client, node.path) node.open = false;

        array_add(*client.scopes, client.variables.count);
        array_add(*client.variables, node);
    }

    client.revision += 1;

    for client.scopes if client.variables[it].open request_members(client, it);
}

list_members :: (client: *Client, parent: int, ok: bool, list: *Json_Value, failure: string) {
    if parent < 0 || parent >= client.variables.count return;

    client.variables[parent].asked = false;
    client.revision += 1;

    // A list that failed is asked for again the next time.
    if !ok {
        say(client, tprint("%: %\n", client.variables[parent].name, failure));
        return;
    }

    client.variables[parent].fetched = true;

    // A "more" row is replaced by what it asked for.
    children := client.variables[parent].children;

    if children.count && client.variables[children[children.count - 1]].more client.variables[parent].children.count -= 1;

    count := 0;

    if list for *member: list.items {
        node: Variable;

        node.name = copy_string(Rpc.text(Rpc.get(member, "name")));
        node.value = copy_string(Rpc.text(Rpc.get(member, "value")));
        node.type_name = copy_string(Rpc.text(Rpc.get(member, "type")));
        node.path = copy_string(tprint("%/%", client.variables[parent].path, node.name));
        node.reference = Rpc.number(Rpc.get(member, "variablesReference"));
        node.indexed = Rpc.number(Rpc.get(member, "indexedVariables"));
        node.parent = parent;
        node.open = node.reference > 0 && was_open(client, node.path);

        at := client.variables.count;

        array_add(*client.variables, node);
        array_add(*client.variables[parent].children, at);
        count += 1;

        if node.open request_members(client, at);
    }

    client.variables[parent].loaded += count;
    total := client.variables[parent].indexed;

    if total > client.variables[parent].loaded && count > 0 {
        node: Variable;

        node.name = copy_string(tprint("% more…", total - client.variables[parent].loaded));
        node.value = copy_string("");
        node.type_name = copy_string("");
        node.path = copy_string(tprint("%/more", client.variables[parent].path));
        node.parent = parent;
        node.more = true;

        array_add(*client.variables[parent].children, client.variables.count);
        array_add(*client.variables, node);
    }
}
