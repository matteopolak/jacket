// Ours: the printed text of declarations compiles again and means what the source did.
#import "Basic";
C :: #import "Compiler";
P :: #import "Program_Print";

reprint :: (code: Code) -> string #compile_time {
    block := cast(*C.Code_Block) C.compiler_get_nodes(code);
    builder: String_Builder;

    for block.statements {
        printed := P.print_expression(*builder, it, true);
        assert(printed);
        append(*builder, ";\n");
    }

    return builder_to_string(*builder);
}

#insert #run reprint(#code {
    Noted :: struct {
        first: int; @one
        second: int; @two @"with a space"
        third := 3; @three
    }

    Base :: struct {
        id := 4;
    }

    Derived :: struct {
        #as using base: Base;
        #as other: int;
    }

    noted_global := 5; @global
    after_the_note := 6;

    called_lambda :: () -> int {
        return (x => x + 1)(2) * 10;
    }

    unchecked_cast :: () -> u8 {
        big := 300;
        small: u8 = xx,no_check big;
        return small;
    }

    results :: () -> (a: int, b := "text") {
        return 1;
    }

    add_context_value :: () -> int {
        value := context;

        push_context,defer_pop value;
        total := 1;
        total += 1;

        return total;
    }
});

main :: () {
    notes := type_info(Noted).members;

    print("% % %\n", notes[0].notes, notes[1].notes, notes[2].notes);

    a, b := results();
    d: Derived;

    print("% % % % %\n", noted_global, after_the_note, a, b, d.id);
    print("% % %\n", called_lambda(), unchecked_cast(), add_context_value());
}

//= stdout
//| ["one"] ["two", "with a space"] ["three"]
//| 5 6 1 text 4
//| 30 44 2
