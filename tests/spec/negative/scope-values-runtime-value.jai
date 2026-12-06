keep :: (caller := #scope_caller) #expand {
    saved := caller;
}

main :: () {
    keep();
}
