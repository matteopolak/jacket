// U+00A0 (no-break space) separates tokens like a space, directly after a name too. The bytes are
// written as escapes in inserted text, which a formatter leaves alone.
#import "Basic";

main :: () {
    x: [..][..] int;

    array_add(*x, ([..] int).{});
    assert(x.count == 1);

    // `µ` starts with the same byte as a no-break space and is still part of a name.
    #insert "µs\xc2\xa0:= 1; z\xc2\xa0:= µs\xc2\xa0+ 1; half :=\xc2\xa0.5; assert(z\xc2\xa0== 2 && half < 1);";
    #insert "text := #string END\nline\nEND\xc2\xa0;\nassert(text == \"line\\n\");";
}
