// The target of `#insert,scope` is a Scope or a Code; a variable is neither.
main :: () {
    target := 3;
    #insert,scope(target) #code {};
}
