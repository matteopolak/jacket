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
