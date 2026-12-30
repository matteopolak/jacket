#import "Basic";

close_when :: (handle: *int, last: bool) {
    if last free(handle);
}

// The call only may release the parameter, and the path from there to the use is still known.
example :: (handle: *int, count: int) {
    close_when(handle, count > 3);

    if count > 1 print("%\n", handle.*);
}

main :: () {
    example(New(int), 3);
}
