peek :: (caller := #scope_caller) #expand {
    x := caller.missing;
}

main :: () {
    value := 1;
    peek();
}
