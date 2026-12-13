// `#dynamic_specialize P(...)` instantiates a polymorphic struct with values compile-time code
// computed while it runs, not constants: arrays and strings built on the spot, numbers, enums
// and types. Equal values give the same type.
#import "Basic";

Kind :: enum {
    ADD;
    MUL;
}

Grid :: struct(kind: Kind, cell: Type, shape: [] s64, scale: float64, tag: string = "") {
    data: [8] cell;
}

grid_type :: (rank: s64, cell: Type, tag: string) -> Type #compile_time {
    shape := NewArray(rank, s64);
    for *shape it.* = (it_index + 1) * 2;
    return #dynamic_specialize Grid(kind = .MUL, cell = cell, shape = shape, scale = 0.5 * rank, tag = tprint("%-%", tag, rank));
}

// The same values, built again in fresh memory.
same_type :: () -> bool #compile_time {
    return grid_type(2, u8, "g") == grid_type(2, u8, "g") && grid_type(2, u8, "g") != grid_type(3, u8, "g");
}

make :: ($rank: s64) -> $RET #modify {
    RET = grid_type(rank, s32, "made");
    return true;
} {
    result: RET;
    return result;
}

build_return :: (rank: s64, caller := #scope_caller) #expand {
    caller.RET = #dynamic_specialize Grid(kind = .ADD, cell = float32, shape = .[rank], scale = 1);
}

made_by_macro :: ($rank: s64) -> $RET #modify {
    build_return(rank);
    return true;
} {
    result: RET;
    return result;
}

main :: () {
    #assert same_type();

    g := make(3);
    T :: type_of(g);

    #assert T.kind == .MUL && T.cell == s32 && T.scale == 1.5 && T.tag == "made-3";
    #assert T.shape.count == 3 && T.shape[0] == 2 && T.shape[2] == 6;
    if type_of(g.data[0]) != s32 exit(1);

    #assert type_of(make(3)) == T;
    #assert type_of(make(2)) != T;

    m := made_by_macro(4);
    M :: type_of(m);

    #assert M.kind == .ADD && M.cell == float32 && M.shape.count == 1 && M.shape[0] == 4 && M.scale == 1.0 && M.tag == "";

    print("% % %\n", T.shape, T.tag, M.shape);
}
