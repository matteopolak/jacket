// Spec conformance: docs/spec/compile-time/directives-insert.md
#import "Basic";
#import "Compiler";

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

// "Placement": data scopes, among them a struct and an enum, and the type of a cast or a member.
Palette :: enum {
    FIRST;
    #insert "SECOND; THIRD;";
}

#insert "Shade :: enum { LIGHT; DARK; }";

Typed_By_Insert :: struct {
    ratio: #insert "float64";
}

truncated :: () -> u8 {
    value := 200;

    return value.(#insert "u8");
}

// "Generating bodies": a procedure or struct body made from a string belongs to the scope of the body.
generated_body :: (n: int) -> int {
    local := 3;

    #insert -> string {
        return "return n + local;";
    }
}

Sized_Box :: struct(N: int) {
    #insert -> string {
        return tprint("values: [%] int;", N);
    }
}

// "Scope": with `#caller_code` or a caller's Scope, the output goes into the scope of the call site.
into_caller :: (code: Code, caller := #scope_caller) #expand {
    local := 1000;

    #insert,scope(caller) code;
}

// "Names a metaprogram adds later": an insert whose operand no source declares yet waits for it.
WAITS_FOR_TAG_CODE :: #string JAI
#insert tag_code;
main :: () {
    #assert FROM_TAG == 5;
}
JAI

#run {
    w := compiler_create_workspace("names added later");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(WAITS_FOR_TAG_CODE, w);
    added := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .PHASE && (cast(*Message_Phase) message).phase == .TYPECHECKED_ALL_WE_CAN && !added {
            added = true;
            add_build_string("tag_code :: \"FROM_TAG :: 5;\";", w);
        }

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE, "the inserted name arrived");
            break;
        }
    }

    compiler_end_intercept(w);
    assert(added);
}

main :: () {
    assert(cast(int) Palette.THIRD == 2 && cast(int) Shade.DARK == 1);

    typed: Typed_By_Insert;

    assert(size_of(type_of(typed.ratio)) == 8 && truncated() == 200);
    assert(generated_body(4) == 7);

    sized: Sized_Box(3);

    assert(sized.values.count == 3);

    local := 10;

    into_caller(#code local += 5);
    assert(local == 15);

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

// test.interpreter_only: true
