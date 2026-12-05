// test: only(.MACOS)
// A CFString made from bytes keeps embedded NULs and multi-byte UTF-8, reports UTF-16 length, and converts back to the same bytes.
#import "Basic";
M :: #import "macOS";

make_cfstring :: (text: string) -> M.CFStringRef {
    return M.CFStringCreateWithBytes(null, text.data, text.count, M.kCFStringEncodingUTF8, 0);
}

main :: () {
    text: [6] u8 = .[#char "a", 0, #char "b", #char " ", 0xC3, 0xA9];
    input := string.{ 6, *text[0] };

    cf := make_cfstring(input);

    assert(cf != null);
    print("length: %\n", M.CFStringGetLength(cf));

    out := M.to_string(cf);

    print("bytes: %\n", out.count);
    print("nul kept: %\n", out[1] == 0);
    print("same bytes: %\n", out == input);
    free(out.data);
    M.CFRelease(cf);

    empty := make_cfstring("");

    print("empty length: %\n", M.CFStringGetLength(empty));
    empty_text := M.to_string(empty);

    print("empty bytes: %\n", empty_text.count);
    M.CFRelease(empty);
}
