#import "Basic";
#import "Compiler";
#import "String";
#import "Program_Print";

// `#align` on a struct or union: the exported node carries it, and printing the code gives it back.
N :: 64;

show :: (code: Code, alignment: s64, written: string) {
    declaration := cast(*Code_Declaration) compiler_get_nodes(code);
    node := cast(*Code_Struct) declaration.expression;
    builder: String_Builder;

    print_expression(*builder, declaration);

    printed := builder_to_string(*builder);

    assert(node.alignment == alignment, "alignment %", node.alignment);
    assert(contains(printed, written), printed);
}

#run {
    show(#code Wide :: struct #align 32 {
        x: u8;
    }, 32, "struct #align 32 {");
    show(#code Either :: union #align 16 {
        x: u8;
    }, 16, "union #align 16 {");
    // The value of a named constant or a parameter is not known from code that was not checked.
    show(#code Sized :: struct(A: int) #align A {
        x: u8;
    }, 0, "struct (A: int) #align A {");
    show(#code Named :: struct #align N {
        x: u8;
    }, 0, "struct #align N {");
}

Again :: #insert #run compiler_get_code(compiler_get_nodes(#code struct #align N {
    x: u8;
}));

main :: () {
    assert(align_of(Again) == 64 && size_of(Again) == 64, "inserted code keeps the alignment");
    print("aligned structs ok\n");
}
