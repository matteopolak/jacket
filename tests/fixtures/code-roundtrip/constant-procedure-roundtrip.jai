#import "Basic";
C :: #import "Compiler";

rebuild :: (code: Code) -> Code {
    root := C.compiler_get_nodes(code);
    return C.compiler_get_code(root, code);
}

Handler :: struct {
    answer: () -> int;
}

// Only the rebuilt code names these, so reading its types is the first use of them.
nine :: () -> int {
    return 9;
}

ten :: () -> int {
    return 10;
}

NINE :: Handler.{ nine };
TABLE :: Handler.[.{ nine }, .{ ten }];

main :: () {
    sum := 0;

    #insert #run rebuild(#code {
        handler := NINE;
        sum += handler.answer();
        for TABLE sum += it.answer();
    });

    assert(sum == 28);
    print("constant procedure roundtrip ok\n");
}
