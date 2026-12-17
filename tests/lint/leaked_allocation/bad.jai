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
