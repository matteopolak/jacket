// `#no_reset` marks a global variable, not a struct member.
Counter :: struct {
    #no_reset hits: int;
}

main :: () {
    c: Counter;
}
