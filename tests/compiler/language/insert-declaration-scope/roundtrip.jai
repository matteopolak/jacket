#import "Basic";
C :: #import "Compiler";

copy :: (code: Code) -> Code {
    root := C.compiler_get_nodes(code);
    return C.compiler_get_code(root, code);
}

main :: () {
    bare :: #run copy(#code value := 2);

    #insert bare;
    assert(value == 2);
    scoped :: #run copy(#code {
        value := 9;
        assert(value == 9);
    });

    #insert scoped;
    assert(value == 2);
    print("roundtrip ok\n");
}
// Cites: [@jblow-stream-2026-01-27-compilersgiving, 2:15:01], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:53:44]
