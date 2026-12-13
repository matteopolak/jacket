#import "Basic";

// A copy of `text` in `allocator`: the parameter takes its type from its default.
copy_text :: (text: string, allocator := context.allocator) -> string {
    result := alloc_string(text.count, allocator);
    memcpy(result.data, text.data, text.count);
    return result;
}
