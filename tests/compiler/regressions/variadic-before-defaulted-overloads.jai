// A variadic parameter followed by a defaulted one still makes its procedure different from an
// overload that takes the same elements as an array: the two coexist, and a call with separate
// values reaches the variadic one.
#import "Basic";

join :: (strings: [] string, flag := false) -> string {
    return tprint("array:%:%", strings.count, flag);
}

join :: (strings: ..string, flag := false) -> string {
    return tprint("variadic:%:%", strings.count, flag);
}

main :: () {
    values := string.["a", "b", "c"];
    from_array := join(values);
    from_values := join("a", "b");
    named := join("a", flag = true);

    print("%\n%\n%\n", from_array, from_values, named);

    assert(from_array == "array:3:false");
    assert(from_values == "variadic:2:false");
    assert(named == "variadic:1:true");
}
// Cites: [@jblow-stream-2021-04-28-compilerino, 2:20:30], [@jblow-stream-2021-07-02-making-thing, 1:15:22]
