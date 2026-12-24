// `#bake_arguments` that fixes every variable of a procedure with `#modify` runs the block on the
// baked values: it sees them, and may change them.
// Ours: a procedure with `$P: Type` and a `#modify`, baked to one type.

#import "Basic";

is_procedure :: ($P: Type, _procedure: P) -> bool #modify {
    return P.(*Type_Info).type == .PROCEDURE, "P must be a procedure type.";
} {
    return true;
}

widened :: ($T: Type) -> int #modify {
    if T == u8 then T = u64;
} {
    return size_of(T);
}

target :: (x: int) {}
Signature :: #type (procedure: (x: int)) -> bool;

check :: () {
    baked: Signature = xx #bake_arguments is_procedure(P = type_of(target));

    assert(baked(target));

    wide :: #bake_arguments widened(T = u8);

    assert(wide() == 8);
    kept :: #bake_arguments widened(T = u16);

    assert(kept() == 2);
}

#run check();

main :: () {
    check();
    print("ok\n");
}
