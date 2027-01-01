#import "Basic";

Parser :: struct {
    depth: int;
}

Owner :: struct {
    parsers: [..] *Parser;
}

// Keeps the parser only in a local array, which dies: the caller still owns it.
open_scratch :: () -> *Parser {
    parsers: [..] *Parser;
    parser := New(Parser);
    array_add(*parsers, parser);
    return parser;
}

open :: (owner: *Owner) -> *Parser {
    parser := New(Parser);
    array_add(*owner.parsers, parser);
    return parser;
}

main :: () {
    parser := New(Parser);
    parser.depth = 3;
    if parser.depth > 2 print("deep\n");

    buffer := cast(*u8) alloc(64);
    buffer[0] = 1;

    name := copy_string("name");
    if name.count > 2 print("long\n");

    scratch := open_scratch();
    scratch.depth = 1;

    // Kept by `owner`, but `owner` dies with this procedure.
    owner: Owner;
    opened := open(*owner);
    opened.depth = 2;
}

// Freed at the end, but not when the procedure leaves early.
leaks_on_return :: (stop: bool) {
    scratch := New(Parser);
    scratch.depth = 1;

    if stop return;

    free(scratch);
}

leaks_on_continue :: (depths: [] int) {
    for depths {
        parser := New(Parser);

        if it == 0 continue;

        parser.depth = it;
        free(parser);
    }
}

leaks_a_measured_value :: (name: string) -> int {
    copy := copy_string(name);

    if name.count > 4 {
        return copy.count;
    }

    free(copy.data);

    return 0;
}

// The branch may be skipped with `parser` still held.
left_only_sometimes :: (stop: bool) -> *Parser {
    parser := New(Parser);

    if parser {
        if stop {
            free(parser);
            return null;
        }
    }

    if stop return null;

    free(parser);

    return null;
}

// The call's result is not what the branch tests.
kept_on_another_failure :: () -> bool {
    name := copy_string("name");
    other, found := read_name();

    if !found return false;

    free(name);
    free(other);

    return true;
}

read_name :: () -> string, bool {
    return copy_string("name"), true;
}

Limits :: struct {
    closed: bool;
}

// `limits` was not given to the call, so it says nothing about what the call returned.
left_for_another_reason :: (limits: Limits) -> bool {
    label := copy_string("label");

    if limits.closed return false;

    free(label);
    return true;
}

describe :: (limits: Limits) -> string {
    return copy_string("limits");
}

// The call was given a copy of `limits`, so it cannot have said how it went.
asked_of_a_copy :: (limits: Limits) -> bool {
    label := describe(limits);

    if limits.closed return false;

    free(label);
    return true;
}

// `#if` adds no scope, so the `return` in it is on the path like any other.
leaks_in_a_compiled_arm :: (stop: bool) {
    scratch := New(Parser);
    scratch.depth = 1;

    #if true {
        if stop return;
    }

    free(scratch);
}
