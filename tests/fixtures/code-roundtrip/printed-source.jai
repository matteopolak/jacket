// What `Program_Print` writes for quoted code, where the spelling must keep what was written.
#import "Basic";
#import "Compiler";
PP :: #import "Program_Print";

printed :: (code: Code) -> string {
    builder: String_Builder;
    assert(PP.print_expression(*builder, compiler_get_nodes(code)));

    return builder_to_string(*builder);
}

// The printed text with its line breaks and indentation as single spaces.
one_line :: (code: Code) -> string {
    builder: String_Builder;
    space := false;

    for printed(code) {
        if it == #char " " || it == #char "\n" {
            space = true;
        } else {
            if space append(*builder, #char " ");

            space = false;
            append(*builder, it);
        }
    }

    return builder_to_string(*builder);
}

check :: (code: Code, expected: string, loc := #caller_location) {
    text := one_line(code);
    assert(text == expected, "printed `%`", text, loc = loc);
}

main :: () {
    #run {
        check(#code struct {
            #as base: int;
        }, "struct { #as base: int; }");
        check(#code struct {
            using #as base: Base;
        }, "struct { #as using base: Base; }");

        // A named result keeps its name: without it the value goes to the first result.
        check(#code () -> x: int, y: int {
            return y = 3;
        }, "() -> (x: int, y: int) { return y = 3; }");

        // A note written as a string keeps its quotes where the bare spelling would end early.
        check(#code {
            a: int; @"two words" @range(1, 64) @"close)" @"a\"b" @plain
        }, "{ a: int @\"two words\" @range(1, 64) @\"close)\" @\"a\\\"b\" @plain ; }");

        // `xx` keeps its modifiers: without them the printed code checks what was not checked.
        check(#code {
            a = xx,no_check b;
            c = xx,trunc d;
            e = xx,force f;
        }, "{ a = (xx,no_check b); c = (xx,truncate d); e = (xx,force f); }");
    };

    print("printed source ok\n");
}
