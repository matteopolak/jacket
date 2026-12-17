// test: only(.MACOS)
// `cfstring_from_string` makes a CFString of the text's UTF-8 bytes, and an empty string makes an empty CFString.
#import "Basic";
M :: #import "macOS";

main :: () {
    text := M.cfstring_from_string("héllo");

    defer M.CFRelease(text);

    print("string type: %\n", M.CFGetTypeID(text) == M.CFStringGetTypeID());
    print("length: %\n", M.CFStringGetLength(text));

    buffer: [16] u8;
    ok := M.CFStringGetCString(text, buffer.data, buffer.count, M.kCFStringEncodingUTF8);

    print("copied: %\n", ok != 0);
    print("text: %\n", to_string(buffer.data));

    empty := M.cfstring_from_string("");

    defer M.CFRelease(empty);
    print("empty length: %\n", M.CFStringGetLength(empty));
}

// Cites: [@rubenbala/uppies, src/platform/platform_macos.jai:530]
//= stdout
//| string type: true
//| length: 5
//| copied: true
//| text: héllo
//| empty length: 0
