// Written by hand beside the generated declarations.

// Makes a CFString holding the UTF-8 text of `text`. The caller owns the result and releases it with `CFRelease`.
//
// ```jai,only(macos)
// name := cfstring_from_string("com.example.app");
// defer CFRelease(name);
// ```
// Sources: [@rubenbala/uppies, src/platform/platform_macos.jai:530]
cfstring_from_string :: (text: string) -> CFStringRef {
    return CFStringCreateWithBytes(null, text.data, text.count, kCFStringEncodingUTF8, 0);
}
