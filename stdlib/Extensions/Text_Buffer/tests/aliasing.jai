// A view that `text_range` or `line_text` returned can be given back to the buffer as the text to add, although adding
// may move or free the bytes it points into.
#import "Basic";
#import "Extensions/Text_Buffer";

main :: () {
    buffer: Text_Buffer;

    defer free_buffer(*buffer);
    insert(*buffer, 0, "duplicate me\n");

    // Typed text lives in the buffer's added bytes, which grow as more is inserted.
    expected: String_Builder;

    defer free_buffers(*expected);
    append(*expected, "duplicate me\n");

    for 1..40 {
        insert(*buffer, buffer.length, text_range(*buffer, 0, 13));
        append(*expected, "duplicate me\n");
    }

    assert(buffer_to_string(*buffer, temp) == builder_to_string(*expected,, temp));
    assert(line_count(*buffer) == 42);

    // Replacing the whole text with part of itself, from either backing array.
    set_text(*buffer, text_range(*buffer, 10, 25));
    assert(buffer_to_string(*buffer, temp) == "me\nduplicate me", "%", buffer_to_string(*buffer, temp));
    set_text(*buffer, text_range(*buffer, 3, 12));
    assert(buffer_to_string(*buffer, temp) == "duplicate", "%", buffer_to_string(*buffer, temp));
    print("ok\n");
}

//= stdout
//| ok
