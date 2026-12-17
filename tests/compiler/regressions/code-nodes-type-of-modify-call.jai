// `compiler_get_nodes` types a quoted call to a polymorph whose `#modify` picks the return type:
// the `#modify` runs, but no macro in the quoted code expands, so a macro may quote its own call.
#import "Basic";
#import "Compiler";

Buf :: struct(n: s64) {
    data: [n] u8;
}

buf :: (n: s64) -> Type #compile_time {
    return #dynamic_specialize Buf(n = n * 2);
}

make :: ($n: s64) -> $RET #modify {
    RET = buf(n);
    return true;
} {
    r: RET;
    return r;
}

typed :: ($fn: Code) -> $RET #modify {
    root := compiler_get_nodes(fn);
    if !root.type return false;
    RET = get_type(root.type);
    return true;
} #expand {
    return #insert fn;
}

twice :: (x: int) -> int {
    return x * 2;
}

checked :: (result: int, $call := #caller_code) -> int #expand {
    label :: #run -> string {
        root := cast(*Code_Procedure_Call) compiler_get_nodes(call);
        inner := cast(*Code_Procedure_Call) root.arguments_sorted[0];
        return (cast(*Code_Ident) inner.procedure_expression).name;
    };

    assert(label == "twice");

    return result;
}

main :: () {
    v := typed(make(3));

    #assert type_of(v) == Buf(6);
    n := checked(twice(3));

    assert(n == 6);
    print("% %\n", v.data.count, n);
}
// Cites: [@jblow-stream-2026-01-27-compilersgiving, 2:15:01], [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31]
