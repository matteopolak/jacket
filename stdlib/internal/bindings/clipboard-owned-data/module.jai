// The public buffer owns these allocations in its canonical Jai allocator
// domain. Its platform facade supplies the display/selection synchronization.
release :: (buffer: *$T) {
    if buffer.text.data Basic.free(buffer.text);
    if buffer.pixels Basic.free(buffer.pixels);

    buffer.text = .{};
    buffer.pixels = null;
    buffer.width = 0;
    buffer.height = 0;
    buffer.pitch = 0;
}

#scope_file
Basic :: #import "Basic";
