// get_absolute_path returns a string from the context allocator, so the caller can free it.

#import "Basic";
#import "File";

main :: () {
    p, ok := get_absolute_path(".");

    print("ok=% p=%\n", ok, p);
    assert(ok);
    free(p); // must not abort
    print("ok\n");
}
