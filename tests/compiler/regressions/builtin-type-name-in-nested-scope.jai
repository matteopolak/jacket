// A procedure body or a struct may declare a name a builtin type has. Only a file-level
// declaration of one is an error.
#import "Basic";

C :: struct {
    int :: #type s32;
    float :: #type float32;
}

answer_of :: ($T: Type) -> int {
    Code :: #run -> string {
        if T == u8 return "return 8;";
        return "";
    };

    #if Code.count > 0 {
        #insert Code;
    } else {
        return size_of(T);
    }
}

twice :: (code: Code) #expand {
    #insert code;
    #insert code;
}

main :: () {
    #assert size_of(C.int) == 4 && size_of(C.float) == 4;

    assert(answer_of(u8) == 8);
    assert(answer_of(u16) == 2);

    count := 0;

    twice(#code count += 1);
    assert(count == 2);

    print("ok\n");
}
