// A `$loc := #caller_location` parameter takes a location passed on explicitly: its type comes from
// the default without the default being read as a `#caller_location` written elsewhere.
#import "Basic";

line_of :: ($loc := #caller_location, _allocator := context.allocator) -> s64 {
    return loc.line_number;
}

outer :: ($loc := #caller_location) -> s64 {
    return line_of(loc, context.allocator);
}

main :: () {
    if outer() != 11 exit(1);
    if line_of() != 12 exit(2);
    print("ok\n");
}
