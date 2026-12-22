// test: only(.MACOS)
// CFData copies its bytes, a CFNumber gives back the value it was made from, and a CFDictionary looks keys up.
#import "Basic";
M :: #import "macOS";

main :: () {
    bytes := "secret";
    data := M.CFDataCreate(null, bytes.data, bytes.count);

    defer M.CFRelease(data);

    print("data length: %\n", M.CFDataGetLength(data));
    print("data: %\n", string.{ M.CFDataGetLength(data), M.CFDataGetBytePtr(data) });
    print("copied: %\n", M.CFDataGetBytePtr(data) != bytes.data);

    value: s32 = 2011;
    number := M.CFNumberCreate(null, M.kCFNumberSInt32Type, *value);

    defer M.CFRelease(number);

    read_back: s64;
    exact := M.CFNumberGetValue(number, M.kCFNumberSInt64Type, *read_back);

    print("number: % %\n", read_back, exact != 0);

    name := M.cfstring_from_string("name");

    defer M.CFRelease(name);
    same_name := M.cfstring_from_string("name");

    defer M.CFRelease(same_name);
    other := M.cfstring_from_string("other");

    defer M.CFRelease(other);

    keys := (*void).[name];
    values := (*void).[data];
    dictionary := M.CFDictionaryCreate(null, keys.data, values.data, keys.count,
        *M.kCFTypeDictionaryKeyCallBacks, *M.kCFTypeDictionaryValueCallBacks);

    defer M.CFRelease(dictionary);

    print("count: %\n", M.CFDictionaryGetCount(dictionary));
    print("found by an equal key: %\n", M.CFDictionaryGetValue(dictionary, cast(*void) same_name) == cast(*void) data);
    print("missing key: %\n", M.CFDictionaryGetValue(dictionary, cast(*void) other) == null);
}

// Cites: [@rubenbala/uppies, src/platform/platform_macos.jai:535], [@rubenbala/uppies, src/platform/platform_macos.jai:550], [@creikey/fastcord, src/video/module.jai:202]
//= stdout
//| data length: 6
//| data: secret
//| copied: true
//| number: 2011 true
//| count: 1
//| found by an equal key: true
//| missing key: true
