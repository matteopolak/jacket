#import "Basic";

Holder :: struct {
    item: *int;
}

clear :: (h: *Holder) {
    h.item = null;
}

// The write through `h` says nothing of `p`, so the path from the release to the use goes past it.
example :: (h: *Holder, flag: bool) {
    p := New(int);
    if flag free(p);
    clear(h);
    print("%\n", p.*);
}

main :: () {
    h: Holder;
    example(*h, true);
}
