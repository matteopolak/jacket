// Spec conformance: docs/spec/compile-time/directives-insert.md
#import "Basic";

// Here strings: the text runs through the terminator word, and no semicolon follows.
HERE :: #string DONE
first
second
DONE

// #insert with a string operand declares at file scope; the string's syntax is read as code.
#insert "inserted_at_file_scope :: 41;";

// A struct body takes members from an inserted string and from `-> string`.
Generated :: struct {
    #insert "alpha: int = 1;";
    #insert -> string {
        return "beta: float64 = 2.5;";
    }
}

// `#insert #run` combines compile-time execution with a format string.
make_getter :: (name: string, value: int) -> string {
    return tprint("% :: () -> int { return %; }", name, value);
}

#insert #run make_getter("seven", 7);

#insert #run tprint("formatted_constant :: %;", 3 * 14);

// `-> Code` with a body returns what `#code` produces.
make_code :: () -> Code {
    return #code 100 + 23;
}

// Scope: inserted code takes the scope of the directive.
add_to_local :: (n: int) -> int {
    local := 10;

    #insert "local += n;";

    #insert -> Code {
        return #code local *= 2;
    }

    return local;
}

// A macro places its Code parameter where `#insert` appears.
twice :: (c: Code) #expand {
    #insert c;
    #insert c;
}

// A for loop's break and continue can be replaced when the body is inserted.
Bucket :: struct {
    items: [4] int;
    count: int;
    stops: int;
    skips: int;
}

for_expansion :: (b: *Bucket, body: Code, flags: For_Flags) #expand {
    for i: 0..b.count - 1 {
        `it := b.items[i];
        #insert (break = {
            b.stops += 1;
            break;
        }, continue = {
            b.skips += 1;
            continue;
        }) body;
    }
}

main :: () {
    assert(HERE == "first\nsecond\n");

    assert(inserted_at_file_scope == 41);

    g: Generated;

    assert(g.alpha == 1 && g.beta == 2.5);

    assert(seven() == 7);
    assert(formatted_constant == 42);

    // An insert in a function body places an expression.
    result := #insert #code 6 * 7;

    assert(result == 42);
    from_code := #insert make_code();

    assert(from_code == 123);

    assert(add_to_local(1) == 22);

    count := 0;

    twice(#code count += 3);
    assert(count == 6);

    b: Bucket;
    b.count = 4;
    b.items = .[1, 2, 3, 4];
    s := 0;

    for b {
        if it == 2 continue;
        if it == 4 break;
        s += it;
    }

    assert(s == 4 && b.stops == 1 && b.skips == 1);
}

// not yet: `#insert_internal` and `#body_text` are not parsed (the file would not compile), so
// their checks are kept as comments.
//
//     sees_internal :: (code: Code) -> int #expand {
//         index := 5;
//         #insert_internal code;
//         return index;
//     }
//     assert(sees_internal(#code index += 2) == 7);
//
//     text_body :: (a: int, b: int) -> int #body_text {
//         return "return a * 10 + b;";
//     }
//     assert(text_body(4, 2) == 42);
