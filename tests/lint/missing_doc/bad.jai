#import "Basic";

parse :: (text: string) -> int {
    return text.count;
}

Point :: struct {
    x: int;
    y: int;
}

Mode :: enum {
    FAST;
    SLOW;
}

Bits :: union {
    a: int;
    b: float;
}

// A comment separated by a blank line is not a doc.

late :: () {}

// An `#if` at the top level holds declarations of the file, in both branches, and a scope
// directive in a branch ends with it.

#if OS == .NONE {
    bare_metal :: () {}
} else {
    hosted :: () {}

    #scope_file

    private_in_branch :: () {}
}

#if CPU == {
    case .X64;
        on_x64 :: () {}
    case;
        elsewhere :: () {}
}

main :: () {
    print("% %\n", parse("a"), Point.{ 1, 2 });
}
