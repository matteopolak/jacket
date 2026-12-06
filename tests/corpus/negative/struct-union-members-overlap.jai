// A union literal sets one member.
U :: union { a: int; b: float; }

main :: () {
    u := U.{a = 1, b = 2.0};
}
