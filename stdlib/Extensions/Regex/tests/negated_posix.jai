// A negated POSIX class is the complement of what the class matches: with letters of either case,
// `[[:^lower:]]` matches no letter at all, as `[^[:lower:]]` does.

// Ours: case folding applies before a POSIX class is negated
#import "Basic";
Regex :: #import "Extensions/Regex";

main :: () {
    for string.["(?i)[[:^lower:]]", "(?i)[^[:lower:]]", "(?i)[[:^alpha:]]", "(?i-u)[[:^upper:]]"] {
        re, error := Regex.compile(it);
        assert(error.kind == .NONE);
        assert(!Regex.is_match(*re, "a") && !Regex.is_match(*re, "A") && Regex.is_match(*re, "1"), "%", it);
        Regex.free(*re);
    }
}

//= exit 0
