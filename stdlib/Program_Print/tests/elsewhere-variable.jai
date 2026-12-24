// Ours: a variable another library provides prints with the one directive it was written with.
#import "Basic";
C :: #import "Compiler";
P :: #import "Program_Print";

printed :: (code: Code) -> string #compile_time {
    block := cast(*C.Code_Block) C.compiler_get_nodes(code);
    builder: String_Builder;

    for block.statements {
        assert(P.print_expression(*builder, it, true));
        append(*builder, ";\n");
    }

    return builder_to_string(*builder);
}

TEXT :: #run printed(#code {
    counter: s32 #elsewhere libc "counter";
    plain: s64 #elsewhere;
});

main :: () {
    print("%", TEXT);
}

//= stdout
//| counter: s32 #elsewhere libc "counter";
//| plain: s64 #elsewhere;
//= exit 0
