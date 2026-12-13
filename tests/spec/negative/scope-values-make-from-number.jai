// `#scope_make` takes the Scope that is to be the parent.
main :: () {
    inner :: #scope_make(5);
    #insert,scope(inner) #code {};
}
