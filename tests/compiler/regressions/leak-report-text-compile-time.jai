// A leak report reads the same made at compile time as made by the running program.
#import "Basic"()(MEMORY_DEBUGGER = true);
#import "String";

Node :: struct {
    next: *Node;
    value: int;
}

// The logged text, kept without allocating so it is in no report.
Text :: struct {
    bytes: [2048] u8;
    count: int;
}

kept: *Node;

collect :: (message: string, data: *void, info: Log_Info) {
    text := cast(*Text) data;

    for message {
        text.bytes[text.count] = it;
        text.count += 1;
    }
}

report :: () -> Text {
    allocations_before_this_call_will_not_be_considered_leaks();

    kept = New(Node);
    kept.next = New(Node);

    for 1..3 New(s64);

    chain := New(Node);
    chain.next = New(Node);
    chain = null;

    text: Text;

    push_context,defer_pop;

    context.logger = collect;
    context.logger_data = *text;
    report_memory_leaks();

    return text;
}

// The lines without the place each trace entry names, which depends on where the library is.
show :: (title: string, text: *Text) {
    print("%:\n", title);

    for line: split(string.{ text.count, text.bytes.data }, "\n") {
        place := find_index_from_left(line, " at ");

        if place >= 0 print("%\n", slice(line, 0, place));
        else if line print("%\n", line);
    }
}

COMPILED :: #run report();

main :: () {
    compiled := COMPILED;
    running := report();

    show("compile time", *compiled);
    show("running", *running);
}

// Ours: jaic's leak report
//= stdout
//| compile time:
//|   1 allocations / 16 bytes; 1 children / 16 bytes
//|     'alloc'
//|     'New'
//|     'report'
//|   3 allocations / 24 bytes; 0 children / 0 bytes
//|     'alloc'
//|     'New'
//|     'report'
//| Memory leaks: 5 allocations / 56 bytes
//| Marked non-leaks: 1 allocations / 16 bytes
//| running:
//|   1 allocations / 16 bytes; 1 children / 16 bytes
//|     'alloc'
//|     'New'
//|     'report'
//|     'main'
//|   3 allocations / 24 bytes; 0 children / 0 bytes
//|     'alloc'
//|     'New'
//|     'report'
//|     'main'
//| Memory leaks: 5 allocations / 56 bytes
//| Marked non-leaks: 1 allocations / 16 bytes
