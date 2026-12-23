// `size_of` reads the member too; `type_of` alone does not.

Piece :: struct {
    rank: int;
}

main :: () {
    x := size_of(Piece.rank);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`rank` is a member of `Piece`, not a constant"
