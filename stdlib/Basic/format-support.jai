#scope_module
formatter_style :: () -> *Print_Style {
    return *context.print_style;
}

// The context callback has one canonical, assert-enabled builder ABI. Other
// Basic configurations retain their buffer layout and copy callback
// output through an owned canonical scratch builder instead of reinterpreting it.
formatter_struct_callback :: (builder: *String_Builder, item: Any, style: *Print_Style) -> bool {
    if !style.struct_printer return false;

    #if ENABLE_ASSERT return style.struct_printer(builder, item, style.struct_printer_data);
    else {
        scratch: Shared_Print.String_Builder;
        scratch.allocator = builder.allocator;
        scratch.subsequent_buffer_size = builder.subsequent_buffer_size;

        // Preserve existing bytes so callbacks may inspect or replace the prefix.
        if builder.initialized {
            start_canonical(*scratch);
            buffer := get_base_buffer(builder);
            while buffer {
                append_canonical(*scratch, get_buffer_data(buffer), buffer.count);
                buffer = buffer.next;
            }
        }

        scratch.failed = builder.failed;
        handled := style.struct_printer(*scratch, item, style.struct_printer_data);

        free_buffers(builder);
        builder.allocator = scratch.allocator;
        builder.subsequent_buffer_size = scratch.subsequent_buffer_size;

        if scratch.initialized {
            buffer := cast(*Shared_Print.String_Builder.Buffer) scratch.initial_bytes.data;
            while buffer {
                // Preserve output even when a callback requests default rendering.
                append(builder, cast(*u8) buffer + size_of(Shared_Print.String_Builder.Buffer), buffer.count);
                buffer = buffer.next;
            }
        }

        builder.failed = builder.failed || scratch.failed;
        release_buffers(*scratch);

        return handled;
    }
}

// Prepares the canonical `scratch` to receive bytes in its own buffer, as `init_string_builder` does for this
// configuration's builder.
start_canonical :: (scratch: *Shared_Print.String_Builder) {
    if scratch.subsequent_buffer_size < 1 scratch.subsequent_buffer_size = Shared_Print.Canonical_Builder.STRING_BUILDER_BUFFER_SIZE;

    base := cast(*Shared_Print.String_Builder.Buffer) scratch.initial_bytes.data;
    base.* = .{};
    base.allocated = scratch.initial_bytes.count - size_of(Shared_Print.String_Builder.Buffer);
    scratch.current_buffer = base;
    set_builder_initialized(scratch, true);
}

// Appends `length` bytes at `bytes` to the canonical `scratch`, adding buffers as it fills.
append_canonical :: (scratch: *Shared_Print.String_Builder, bytes: *u8, length: s64) {
    data, count := bytes, length;

    while count > 0 {
        buffer := scratch.current_buffer;
        room := buffer.allocated - buffer.count;

        if room == 0 {
            if !grow_builder(scratch, count) return;
            continue;
        }

        part := min(room, count);

        memcpy(cast(*u8) buffer + size_of(Shared_Print.String_Builder.Buffer) + buffer.count, data, part);
        buffer.count += part;
        data += part;
        count -= part;
    }
}

formatter_error :: (style: *Print_Style, message: string) {
    if style.log_runtime_errors context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
}

formatter_repeat :: (builder: *String_Builder, byte: u8, count: s64) {
    remaining := count;
    while remaining > 0 {
        range := ensure_contiguous_space_and_return_available_range(builder);

        if builder.failed return;

        amount := min(remaining, range.count);

        memset(range.data, byte, amount);
        advance_through_ensured_space(builder, amount);
        remaining -= amount;
    }
}
