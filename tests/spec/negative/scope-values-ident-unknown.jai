// `#scope_ident` names a declaration that exists.
main :: () {
    where :: #scope_ident(missing);
    #insert,scope(where) #code {};
}
