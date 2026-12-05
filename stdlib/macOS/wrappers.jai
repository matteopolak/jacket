// Returns the UTF-8 bytes of `cfstring` as a string.
//
// The bytes are allocated with `context.allocator`, and the caller frees them. An empty `cfstring` gives
// `""`. Aborts when the allocation or the conversion fails.
to_string :: (cfstring: CFStringRef) -> string {
    length := CFStringGetLength(cfstring);
    if length == 0 return "";

    capacity := CFStringGetMaximumSizeForEncoding(length, kCFStringEncodingUTF8);
    if capacity < 0 binding_abort();

    memory := context.allocator.proc(.ALLOCATE, capacity, 0, null, context.allocator.data);
    if !memory binding_abort();

    used: CFIndex;
    converted := CFStringGetBytes(cfstring, CFRange.{ 0, length }, kCFStringEncodingUTF8, 0, 0,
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
