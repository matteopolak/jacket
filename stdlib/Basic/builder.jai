#scope_module
Builder_Types :: #import "internal/basic-builder-types"(ENABLE_ASSERT = ENABLE_ASSERT);
#scope_export

// Builds a string from many pieces without copying it each time. Declare a `String_Builder`, `append` or
// `print_to_builder` to it, then take the text with `builder_to_string` or print it with `write_builder`.
//
// A builder starts with 4 KiB of room inside it and takes more from the context allocator in effect
// when it is first used. It must not be copied while in use. Call `free_buffers` when done with it,
// unless `builder_to_string` or `write_builder` has just emptied it. If memory runs out the builder is
// marked failed and ignores further appends. `flags & .INITIALIZED` tells whether the builder has been
// prepared yet, as `initialized` does.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append(*builder, "a");
// append(*builder, #char "b");
// print_to_builder(*builder, "%", 3);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "ab3");
// ```
// Sources: [@jblow-stream-2025-08-01-vibe-coding, 0:16:15], [@jblow-stream-2020-07-23-lets-see-if-new-microphone-makes, 0:29:51], [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:07:29]
String_Builder :: Builder_Types.String_Builder;
STRING_BUILDER_BUFFER_SIZE :: Builder_Types.STRING_BUILDER_BUFFER_SIZE;

// The first buffer of `builder`, the one stored inside it. Later buffers follow its `next` chain.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append(*builder, "abc");
// assert(get_base_buffer(*builder).count == 3);
// ```
// Sources: [@petengine/petengine, source/common/debug.jai:429], [@dlandahl/theos-2, kernel/kernel.jai:393], [@rluba/jai-redis, module.jai:366]
get_base_buffer :: inline (builder: *String_Builder) -> *String_Builder.Buffer {
    return cast(*String_Builder.Buffer) builder.initial_bytes.data;
}

// The buffer `builder` appends to now, the last of its chain. Prepares the builder first if needed.
// Sources: [@onelivesleft/jai-string, Strings/Strings.jai:1885], [@n00bmind/json.jai, modules/unotest.jai:571], [@n00bmind/unotest, unotest.jai:614]
get_current_buffer :: inline (builder: *String_Builder) -> *String_Builder.Buffer {
    if !builder.initialized init_string_builder(builder);
    return builder.current_buffer;
}

// The first byte of `buffer`'s text, which follows its header. `buffer.count` bytes are in use.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append(*builder, "hi");
// assert(get_buffer_data(get_base_buffer(*builder))[1] == #char "i");
// ```
// Sources: [@petengine/petengine, source/common/debug.jai:431], [@rluba/jai-redis, module.jai:368], [@onelivesleft/jai-string, Strings/Strings.jai:1887]
get_buffer_data :: inline (buffer: *String_Builder.Buffer) -> *u8 {
    return cast(*u8) buffer + size_of(String_Builder.Buffer);
}

// Prepares `builder` for use. Every other builder procedure does this for you, so the only reason to call it is to pick
// `buffer_size`, the size of the buffers added after the first (4 KiB by default). The builder takes the current context
// allocator. Calling it on a prepared builder does nothing.
//
// ```jai
// builder: String_Builder;
// init_string_builder(*builder, 64 * 1024);
// defer free_buffers(*builder);
// append(*builder, "ready");
// assert(builder_string_length(*builder) == 5);
// ```
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:519], [@exercism/jai, exercises/shared/generator/formatting.jai:3], [@weirdbirds/jay_ecs, world.jai:203]
init_string_builder :: (builder: *String_Builder, buffer_size := -1) {
    if builder.initialized return;
    if !builder.allocator.proc builder.allocator = context.allocator;

    builder.subsequent_buffer_size = buffer_size;
    if builder.subsequent_buffer_size < 1 builder.subsequent_buffer_size = STRING_BUILDER_BUFFER_SIZE;

    base := get_base_buffer(builder);
    base.* = .{};
    base.allocated = builder.initial_bytes.count - size_of(String_Builder.Buffer);
    builder.current_buffer = base;
    set_builder_initialized(builder, true);
} @Opens

// Returns a pointer to `bytes` of free space at the end of `builder`, or null if the builder failed. Write there, then call
// `advance_through_ensured_space`. See `ensure_contiguous_space_and_return_available_range` for the slice form.
// Sources: [@luisthiamnye/butterytaskbar2, main.jai:618], [@katajisto/trueno, modules/Simple_Package_Reader/module.jai:179], [@corruptmemory/jai-fun, modules/Linux_Display/ldw_display.jai:786]
ensure_contiguous_space :: (builder: *String_Builder, bytes: s64) -> pointer: *void {
    assert(bytes >= 0);
    if builder.failed return null;

    buffer := get_current_buffer(builder);
    if bytes > buffer.allocated - buffer.count {
        if !grow_builder(builder, bytes) return null;
        buffer = builder.current_buffer;
    }

    #if ENABLE_ASSERT buffer.ensured_count = bytes;

    return get_buffer_data(buffer) + buffer.count;
}

// Makes sure `builder` has at least `minimum_bytes` of free space in one piece and returns all of it as a slice. Write into
// the slice, then call `advance_through_ensured_space` with the number of bytes you used. Use it to format straight into the
// builder instead of building a temporary string first. An empty slice means the builder failed.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// space := ensure_contiguous_space_and_return_available_range(*builder, 8);
// space[0] = #char "h";
// space[1] = #char "i";
// advance_through_ensured_space(*builder, 2);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "hi");
// ```
// Sources: [@jblow-stream-2022-11-01-delivering-value-people, 0:07:15], [@gmoshkin/dotfiles, jai/clipboard.jai:60], [@rluba/bureaucrat, module.jai:862]
ensure_contiguous_space_and_return_available_range :: (builder: *String_Builder, minimum_bytes := 1) -> [] u8 {
    memory := ensure_contiguous_space(builder, minimum_bytes);
    if !memory return .{};

    available := builder.current_buffer.allocated - builder.current_buffer.count;

    #if ENABLE_ASSERT builder.current_buffer.ensured_count = available;

    return .{ available, cast(*u8) memory };
}

// Adds a new buffer to the end of `builder`, of its buffer size, and makes it current. Returns
// `false`, and marks the builder failed, when the allocator returns null. `append` calls this
// itself; call it only when writing into buffers by hand.
// Sources: [@gmoshkin/dotfiles, jai/modules/My_File.jai:25]
expand :: (builder: *String_Builder) -> bool {
    if !builder.initialized init_string_builder(builder);
    return grow_builder(builder, 1);
}

// Appends everything in `steal_from` to `builder` and leaves `steal_from` empty. When both use the same allocator the
// buffers are moved instead of copied. Handy when threads fill their own builders and one of them joins the results.
//
// ```jai
// a: String_Builder;
// b: String_Builder;
// defer free_buffers(*a);
// defer free_buffers(*b);
// append(*a, "one ");
// append(*b, "two");
// append_and_steal_buffers(*a, *b);
// assert(builder_string_length(*b) == 0);
// text := builder_to_string(*a);
// defer free(text);
// assert(text == "one two");
// ```
// Sources: [@zexyp/ruckus, modules/jai-vulkan/generate.jai:119], [@segcore/jai-protobuf, generator.jai:457], [@apilatosba/nvidia_sadeg, modules/ApilaSpirv.jai:1869]
append_and_steal_buffers :: (builder: *String_Builder, steal_from: *String_Builder) {
    assert(builder != steal_from);
    if !steal_from.initialized return;

    if builder.failed || steal_from.failed {
        builder.failed = true;
        return;
    }

    if !builder.initialized init_string_builder(builder);

    base := get_base_buffer(steal_from);

    if builder.allocator.proc != steal_from.allocator.proc || builder.allocator.data != steal_from.allocator.data {
        buffer := base;
        while buffer {
            append(builder, get_buffer_data(buffer), buffer.count);
            if builder.failed return;
            buffer = buffer.next;
        }

        reset(steal_from);

        return;
    }

    // Inline storage belongs to the source object; heap buffers can change owners.
    append(builder, get_buffer_data(base), base.count);
    if builder.failed return;

    if base.next {
        builder.current_buffer.next = base.next;
        builder.current_buffer = steal_from.current_buffer;
        base.next = null;
    }

    reset(steal_from);
}

// Counts the first `bytes` of the space from `ensure_contiguous_space` as written. `bytes` must not be more than the space
// that was ensured.
// Sources: [@gmoshkin/dotfiles, jai/clipboard.jai:62], [@rluba/bureaucrat, module.jai:872], [@rluba/jai-redis, module.jai:70]
advance_through_ensured_space :: (builder: *String_Builder, bytes: s64) {
    assert(builder.initialized && bytes >= 0 && bytes <= builder.current_buffer.allocated - builder.current_buffer.count);

    #if ENABLE_ASSERT {
        assert(bytes <= builder.current_buffer.ensured_count);
        builder.current_buffer.ensured_count -= bytes;
    }

    builder.current_buffer.count += bytes;
}

// Appends `length` bytes at `s` to `builder`. A negative `length` marks the builder as failed.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// data := u8.[1, 2, 3];
// append(*builder, data.data, 3);
// assert(builder_string_length(*builder) == 3);
// ```
// Sources: [@jblow-stream-modern-c, 2:19:31], [@valigo-2026-05-19-world-not-ready-jai, 0:22:07], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:23:04]
append :: (builder: *String_Builder, s: *u8, length: s64) {
    // The common case: the text fits in the buffer being filled.
    if builder.initialized && !builder.failed && length >= 0 {
        buffer := builder.current_buffer;
        used := buffer.count;

        if length <= buffer.allocated - used {
            memcpy(get_buffer_data(buffer) + used, s, length);
            buffer.count = used + length;
            #if ENABLE_ASSERT buffer.ensured_count = 0;
            return;
        }
    }

    memory := ensure_contiguous_space(builder, length);
    if !memory return;

    memcpy(memory, s, length);
    advance_through_ensured_space(builder, length);
} @Opens

// Appends the string `s` to `builder`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append(*builder, "hello, ");
// append(*builder, "world");
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "hello, world");
// ```
// Sources: [@jblow-stream-modern-c, 2:19:31], [@valigo-2026-05-19-world-not-ready-jai, 0:22:07], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:23:04]
append :: inline (builder: *String_Builder, s: string) {
    append(builder, s.data, s.count);
} @AppendsString @Opens

// Appends one byte to `builder`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append(*builder, #char "A");
// append(*builder, #char "B");
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "AB");
// ```
// Sources: [@jblow-stream-modern-c, 2:19:31], [@valigo-2026-05-19-world-not-ready-jai, 0:22:07], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:23:04]
append :: inline (builder: *String_Builder, byte: u8) {
    if builder.initialized && !builder.failed {
        buffer := builder.current_buffer;
        used := buffer.count;

        if used < buffer.allocated {
            get_buffer_data(buffer)[used] = byte;
            buffer.count = used + 1;
            #if ENABLE_ASSERT buffer.ensured_count = 0;
            return;
        }
    }

    append(builder, *byte, 1);
} @Opens

// Appends the raw bytes of the value `pointer` points to, as they sit in memory.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// value: u32 = 0x01020304;
// append_by_pointer(*builder, *value);
// assert(builder_string_length(*builder) == 4);
// ```
// Sources: [@mariuzm/jai-lsp-scratch, server/src/lang/cache.jai:165], [@quattromusic/6502-simulator, src/engine/dx11.jai:161], [@onelivesleft/jai-remedy, Remedy/control.jai:804]
append_by_pointer :: inline (builder: *String_Builder, pointer: *$T) {
    append(builder, cast(*u8) pointer, size_of(T));
}

// Appends the bytes of `x`, by value. The same as [append_by_pointer] with `*x`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// simple_memcpy(*builder, cast(u16) 7);
// assert(builder_string_length(*builder) == 2);
// ```
// Sources: [@katajisto/trueno, modules/Simple_Package_Reader/module.jai:183]
simple_memcpy :: inline (builder: *String_Builder, x: $T) {
    append_by_pointer(builder, *x);
}

// The number of bytes in `builder`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// assert(builder_string_length(*builder) == 0);
// append(*builder, "abc");
// assert(builder_string_length(*builder) == 3);
// ```
// Sources: [@segcore/jai-protobuf, generator.jai:601], [@demonkingswarn/stream-timer, modules/Qrencode/module.jai:88], [@ivo-balbaert/the_way_to_jai, examples/19/19.3_string_builder.jai:16]
builder_string_length :: (builder: *String_Builder) -> int {
    if !builder.initialized return 0;

    buffer := get_base_buffer(builder);
    total: s64;

    while buffer {
        total += buffer.count;
        buffer = buffer.next;
    }

    return total;
}

// Frees the memory `builder` took from its allocator and puts it back in its empty state, clearing a failure too. The
// builder can be used again afterwards. `builder_to_string` and `write_builder` already do this, so you only need it for a
// builder you abandon.
//
// ```jai
// builder: String_Builder;
// append(*builder, "scratch");
// free_buffers(*builder);
// assert(builder_string_length(*builder) == 0);
// ```
// Sources: [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:07:44], [@jblow-stream-2022-07-11-bananas-resurrection, 2:55:28], [@rluba/jai-postgres, module.jai:550]
free_buffers :: (builder: *String_Builder) {
    release_buffers(builder);
}

// Empties `builder` and frees its extra buffers so it can be used again.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// append(*builder, "old");
// reset(*builder);
// append(*builder, "new");
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "new");
// ```
// Sources: [@segcore/jai-protobuf, generator.jai:458], [@demonkingswarn/stream-timer, modules/Qrencode/module.jai:107], [@stvff/manyfold, modules/manyfold.jai:412]
reset :: (builder: *String_Builder) {
    #if ENABLE_ASSERT {
        // Space ensured in the inline buffer survives a reset, so code that ensures space, takes
        // the string and then advances over what it wrote is not rejected.
        ensured: s64;
        if builder.initialized ensured = get_base_buffer(builder).ensured_count;
    }

    free_buffers(builder);
    init_string_builder(builder, builder.subsequent_buffer_size);

    #if ENABLE_ASSERT get_base_buffer(builder).ensured_count = ensured;
}

// The text in `builder` as a new string, allocated with `allocator`, the context allocator by default (not the builder's).
// You free it. The builder is emptied afterwards unless `do_reset` is `false`. `extra_bytes_to_prepend` leaves that many
// unwritten bytes in front of the text. A failed builder gives an empty string.
//
// ```jai
// builder: String_Builder;
// append(*builder, "total: ");
// print_to_builder(*builder, "%", 42);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "total: 42");
// ```
// Sources: [@jblow-stream-2025-03-17-documentholio, 1:35:50], [@jblow-stream-2022-06-02-magical-soda-incantation-cam-pwning-boxes, 2:05:39], [@corruptmemory/jai-wayland, src/xml.jai:265]
builder_to_string :: (builder: *String_Builder, extra_bytes_to_prepend := 0, do_reset := true, allocator := context.allocator) -> string {
    assert(extra_bytes_to_prepend >= 0);
    if builder.failed return "";

    result := alloc_string(builder_string_length(builder) + extra_bytes_to_prepend, allocator);
    cursor := extra_bytes_to_prepend;

    if builder.initialized {
        buffer := get_base_buffer(builder);
        while buffer {
            memcpy(result.data + cursor, get_buffer_data(buffer), buffer.count);
            cursor += buffer.count;
            buffer = buffer.next;
        }
    }

    if do_reset reset(builder);

    return result;
}

// Writes the text in `builder` to standard output, or standard error with `to_standard_error`, and returns the byte count.
// The builder is emptied afterwards unless `do_reset` is `false`.
//
// ```jai
// builder: String_Builder;
// append(*builder, "to the console\n");
// written := write_builder(*builder);
// assert(written == 15);
// ```
// Sources: [@creikey/fastcord, src/discord/testing.jai:73], [@weirdbirds/jay_logger, package.jai:30], [@fda0/mati-engine, uci.jai:95]
write_builder :: (builder: *String_Builder, do_reset := true, to_standard_error := false) -> s64 {
    if builder.failed return 0;

    total := builder_string_length(builder);

    if builder.initialized {
        buffer := get_base_buffer(builder);
        while buffer {
            write_string(string.{ buffer.count, get_buffer_data(buffer) }, to_standard_error);
            buffer = buffer.next;
        }
    }

    if do_reset reset(builder);

    return total;
}

#scope_module
// Sets or clears `initialized` and the `.INITIALIZED` flag that mirrors it. Takes any builder layout.
set_builder_initialized :: inline (builder: *$B, on: bool) {
    builder.initialized = on;
    if on builder.flags |= .INITIALIZED;
    else builder.flags &= ~ .INITIALIZED;
}

// Adds a buffer of at least `minimum_capacity` bytes after the current one and makes it current. Takes any builder
// layout, so Basic can also fill the assert-enabled builder that print callbacks receive.
grow_builder :: (builder: *$B, minimum_capacity: s64) -> bool {
    if builder.failed return false;

    capacity := max(minimum_capacity, builder.subsequent_buffer_size);
    if capacity > 0x7fffffffffffffff - size_of(B.Buffer) {
        builder.failed = true;
        return false;
    }

    buffer := cast(*B.Buffer) allocator_call(builder.allocator, .ALLOCATE, capacity + size_of(B.Buffer), 0, null);
    if !buffer {
        builder.failed = true;
        return false;
    }

    buffer.* = .{};
    buffer.allocated = capacity;
    builder.current_buffer.next = buffer;
    builder.current_buffer = buffer;

    return true;
}

// Frees the buffers `builder` added and leaves it unprepared. Takes any builder layout, as `grow_builder` does.
release_buffers :: (builder: *$B) {
    if !builder.initialized return;

    base := cast(*B.Buffer) builder.initial_bytes.data;
    buffer := base.next;

    while buffer {
        next := buffer.next;
        allocator_call(builder.allocator, .FREE, 0, buffer.allocated + size_of(B.Buffer), buffer);
        buffer = next;
    }

    base.* = .{};
    builder.current_buffer = null;
    set_builder_initialized(builder, false);
    builder.failed = false;
}
