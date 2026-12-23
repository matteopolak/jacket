// A call node flagged RETURNS_PROCEDURE_POINTER_ONLY, inserted again, is the procedure the call
// resolves to: nothing is called.
// Ours: how jaic reads the flag, which public metaprograms set to get the procedure a call resolves to.
#import "Basic";
#import "Compiler";

calls := 0;

pick :: (x: int) -> int {
    calls += 1;
    return 1;
}

pick :: (x: string) -> int {
    calls += 1;
    return 2;
}

procedure_of :: (code: Code) -> Code {
    call := compiler_get_nodes(code).(*Code_Procedure_Call);
    call.flags |= .RETURNS_PROCEDURE_POINTER_ONLY;
    return compiler_get_code(call, code);
}

main :: () {
    by_string := #insert -> Code {
        return procedure_of(#code pick(""));
    };
    by_int := #insert -> Code {
        return procedure_of(#code pick(0));
    };

    assert(calls == 0);
    assert(by_string("a") == 2 && by_int(1) == 1);
    assert(calls == 2);
    print("ok\n");
}
