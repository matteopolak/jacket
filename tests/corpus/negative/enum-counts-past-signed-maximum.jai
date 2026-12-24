// Counting on from a signed type's largest number is an error, not its smallest number.
E :: enum s8 {
    LAST :: 127;
    NEXT;
}

main :: () {
    e := E.NEXT;
}
