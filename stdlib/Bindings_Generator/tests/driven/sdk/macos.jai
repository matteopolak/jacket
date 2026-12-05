M :: #import "macOS";

libc :: #library,system "c";

#import "internal/libc";

abort :: c_abort;

check :: (value: bool) {
    if !value abort();
}

make_cfstring :: (text: string) -> M.CFStringRef {
    return M.CFStringCreateWithBytes(null, text.data, text.count, M.kCFStringEncodingUTF8, 0);
}

main :: () {
    original := "UTF-8: café\0tail";
    text := make_cfstring(original);

    check(text != null);
    defer M.CFRelease(text);
    result := M.to_string(text);

    defer context.allocator.proc(.FREE, 0, 0, result.data, context.allocator.data);
    check(result == original);
    empty := make_cfstring("");

    check(empty != null);
    defer M.CFRelease(empty);
    check(M.to_string(empty).count == 0);
}
