// Ours: a callback may release its argument, which is then reset.
#import "Basic";

In :: struct {
    callback: (i: *In);
    buffer: [..] u8;
}

post :: (input: *In) {
    if input.callback input.callback(input);
    array_reset(*input.buffer);
}

main :: () {
    i: In;
    post(*i);
}
