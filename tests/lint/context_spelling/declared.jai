#import "Basic";

Context :: struct {
    id: int;
}

current: Context;

keep :: (c: *Context) {
    current = c.*;
}

main :: () {
    value := Context.{ id = 3 };
    keep(*value);
    print("%\n", current.id);
}
