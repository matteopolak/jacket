#import "Basic";

Holder :: struct {
    text: string;
}

// What `h.text` held is gone when `last` is set, though `h.text` itself has a new value.
clear_when :: (h: *Holder, last: bool) {
    if last {
        free(h.text);
        h.text = "";
    }
}

example :: (last: bool, count: int) {
    h: Holder;
    h.text = copy_string("a");
    old := h.text;

    clear_when(*h, last);

    if count > 1 print("%\n", old);
}

main :: () {
    example(true, 2);
}
