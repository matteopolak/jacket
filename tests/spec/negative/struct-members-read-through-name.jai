// A member that is not constant needs an instance.

Piece :: struct {
    rank: int;
}

main :: () {
    x := Piece.rank;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`rank` is a member of `Piece`, not a constant"
