// CF Create-rule results belong to the caller. Converted Jai bytes use the
// current context allocator and preserve embedded NULs.
// Returns a new `CFStringRef` holding the UTF-8 bytes of `str`.
//
// The caller owns the result and releases it with `CFRelease`.
cfstring_from_string :: (str: string) -> CFStringRef {
    return CFStringCreateWithBytes(null, str.data, str.count, cast(u32) kCFStringEncodingUTF8, 0);
}

// Returns the UTF-8 bytes of `cfstring` as a string.
//
// The bytes are allocated with `context.allocator`, and the caller frees them. An empty `cfstring` gives
// `""`. Aborts when the allocation or the conversion fails.
to_string :: (cfstring: CFStringRef) -> string {
    length := CFStringGetLength(cfstring);
    if length == 0 return "";

    capacity := CFStringGetMaximumSizeForEncoding(length, cast(u32) kCFStringEncodingUTF8);
    if capacity < 0 binding_abort();

    memory := context.allocator.proc(.ALLOCATE, capacity, 0, null, context.allocator.data);
    if !memory binding_abort();

    used: CFIndex;
    converted := CFStringGetBytes(cfstring, CFRange.{ 0, length }, cast(u32) kCFStringEncodingUTF8, 0, 0,
                                  cast(*u8) memory, capacity, *used);

    if converted != length {
        context.allocator.proc(.FREE, 0, 0, memory, context.allocator.data);
        binding_abort();
    }

    return .{ data = cast(*u8) memory, count = used };
}

#scope_file
libc :: #library,system "c"; @native(external)

#import "internal/libc";

binding_abort :: c_abort;
