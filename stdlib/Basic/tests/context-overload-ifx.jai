// An `ifx` argument picks the overload that takes the type of its branches.
consume :: (value: int) #expand {}
consume :: (value: string) #expand {}

make :: () -> int {
    return 7;
}

main :: () {
    consume(ifx true then make() else 0);
}

//= stdout
