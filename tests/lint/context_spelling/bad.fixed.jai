#import "Basic";

saved: #Context;

keep :: (c: *#Context) {
    saved = c.*;
}

main :: () {
    current: #Context;
    keep(*current);
    print("%\n", size_of(#Context) > 0);
}
