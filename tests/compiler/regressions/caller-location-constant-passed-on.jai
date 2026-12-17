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
    if outer() != 14 exit(1);
    if line_of() != 15 exit(2);
    print("ok\n");
}
// Cites: [@valigo-2026-05-19-world-not-ready-jai, 0:25:06], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:06]
