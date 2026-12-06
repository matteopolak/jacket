// A name must be declared in the given Scope or one enclosing it.
look :: (where := #scope_caller) -> int #expand {
    return where.absent;
}

main :: () {
    x := look();
}
