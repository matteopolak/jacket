// A macro run in a procedure body adds a global with `add_build_string`; procedures checked
// before and after the body that expands it use the global.
#import "Basic";
#import "Compiler";

Global :: (code: Code) #expand {
    #run add_build_string(tprint("%;", code_to_text(code)));
}

code_to_text :: (code: Code) -> string #expand {
    nodes := compiler_get_nodes(code);
    builder: String_Builder;
    print_expression(*builder, nodes);
    return builder_to_string(*builder,, temp);
}

#import "Program_Print";

setup :: () {
    Global(#code counter: s32);
    counter = 5;
}

show :: () {
    print("%\n", counter);
}

// Uses the global before the procedure that declares it is reached from `main`.
early :: () {
    print("%\n", counter);
}

main :: () {
    early();
    setup();
    show();
}
