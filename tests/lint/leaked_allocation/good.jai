#import "Basic";

Parser :: struct {
    depth: int;
}

registry: [..] *Parser;

consume :: (parser: *Parser) {
    print("depth %\n", parser.depth);
}

make :: () -> *Parser {
    parser := New(Parser);
    parser.depth = 1;
    return parser;
}

Owner :: struct {
    parsers: [..] *Parser;
}

// Keeps the parser in storage the caller reaches: `owner.parsers` owns it, not the caller.
open :: (owner: *Owner) -> *Parser {
    parser := New(Parser);
    array_add(*owner.parsers, parser);
    return parser;
}

// The same, in a global.
open_registered :: () -> *Parser {
    parser := New(Parser);
    array_add(*registry, parser);
    return parser;
}

// The same, through a procedure that keeps it.
open_kept :: (owner: *Owner) -> *Parser {
    parser := New(Parser);
    keep(owner, parser);
    return parser;
}

keep :: (owner: *Owner, parser: *Parser) {
    array_add(*owner.parsers, parser);
}

// Opened into an owner the caller passed in, which the caller frees.
open_into :: (owner: *Owner) {
    opened := open(owner);
    opened.depth = 1;

    kept := open_kept(owner);
    kept.depth = 2;
}

// Temporary storage is reset by the program, not freed.
temporary :: () {
    push_allocator(temp);

    scratch := New(Parser);
    scratch.depth = 4;
}

temporary_call :: () {
    quick := New(Parser,, allocator = temp);
    quick.depth = 5;
}

main :: () {
    // Freed, directly and by `defer`.
    freed := New(Parser);
    freed.depth = 1;
    free(freed);

    deferred := New(Parser);

    defer free(deferred);
    deferred.depth = 2;

    // Handed to another procedure, or kept somewhere that outlives the local.
    passed := New(Parser);

    consume(passed);

    kept := New(Parser);

    array_add(*registry, kept);

    // The address of the local may be handed on.
    owner := New(Parser);
    slot := *owner;
    slot.* = null;

    other := make();

    consume(other);
    free(other);

    temporary();
    temporary_call();

    registered := open_registered();
    registered.depth = 3;
}

// Every way out has freed or handed on the memory, or it may hold nothing.
freed_before_return :: (stop: bool) {
    parser := New(Parser);

    if stop {
        free(parser);
        return;
    }

    free(parser);
}

deferred_before_return :: (stop: bool) {
    parser := New(Parser);
    defer free(parser);

    if stop return;
}

failed_allocation :: () {
    parser := New(Parser);

    if !parser return;

    if parser == null return;

    free(parser);
}

freed_on_some_path :: (keep_it: bool) {
    parser := New(Parser);

    if !keep_it free(parser);

    if keep_it return;
}

returned_early :: (stop: bool) -> *Parser {
    parser := New(Parser);

    if stop return parser;

    free(parser);
    return null;
}

// `break` and `continue` here stay where `parser` lives.
loops_within :: () {
    parser := New(Parser);

    for 0..3 {
        if it == 1 continue;
        if it == 2 break;
    }

    while parser.depth < 3 {
        parser.depth += 1;

        if parser.depth == 2 break;
    }

    free(parser);
}

// Past a branch that always leaves, `parser` is null.
left_when_there :: () -> *Parser {
    parser := New(Parser);

    if parser {
        free(parser);
        return null;
    }

    return null;
}

Reader :: struct {
    bad: bool;
}

read_from :: (reader: *Reader) -> string {
    if reader.bad return "";

    return copy_string("name");
}

// The reader says the read failed, so nothing was returned.
read_failed :: () -> bool {
    reader: Reader;
    text := read_from(*reader);

    if reader.bad return false;

    free(text);

    return true;
}

// Past `error.count > 0` with an exit, `error` holds nothing.
no_error_left :: (reader: *Reader, stop: bool) -> string {
    error := read_from(reader);

    if error.count > 0 return error;
    if stop return "stopped";

    return copy_string("done");
}
