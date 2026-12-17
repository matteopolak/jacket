#import "Protocol_For_Memory_Visualization";
#import "Jai_Lexer";

lexes_as :: (text: string, type: Token_Type) -> bool {
    lexer: Lexer;
    set_input_from_string(*lexer, text);
    return peek_next_token(*lexer).type == type;
}

probe :: () -> bool {
    if !lexes_as("_Zed9", .IDENT) || !lexes_as("9", .NUMBER) || !lexes_as("1.0e300", .NUMBER) return false;
    if lexes_as("@", .IDENT) || lexes_as("9", .IDENT) return false;

    first, second: s64;
    identical := Alloc_And_Free_Traces.{ *first, *second };
    unequal := Alloc_And_Free_Traces.{ *first, *first };

    if !compare_alloc_and_free_traces(identical, identical) return false;
    if compare_alloc_and_free_traces(identical, unequal) return false;

    return true;
}

VERIFIED :: #run probe();
#assert VERIFIED;
// Cites: [@kujukuju/kodajai, src/shaders/hotswap/ExternalShaderLoader.jai:33], [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:1074]
