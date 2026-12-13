// The target of `#insert,scope` is a Scope or a Code, not a number.
LIMIT :: 3;

main :: () {
    #insert,scope(LIMIT) #code {};
}
