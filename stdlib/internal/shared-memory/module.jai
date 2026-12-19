// Layout of the shared region of a Shared_Memory_Channel: the tags, offsets and records that both ends agree on.

// The version of the channel layout in shared memory.
LAYOUT_REVISION :: 1;
// The text that starts the header of a channel.
REGION_TAG :: "ShmC";
// The text that starts each message of a channel.
ENTRY_TAG :: "ShmM2022";
// The value written where the message data wraps around to the start of the buffer.
WRAP_MARK :: 0xcafebabef00dface;
// Where the header that depends on the OS starts, in bytes from the start of the region.
NATIVE_TAG_AT :: 64;
// Where the message queue header starts, in bytes from the start of the region.
CURSORS_AT :: 128;
// Where the message data starts, in bytes from the start of the region.
RING_AT :: 256;
// The bytes each message takes besides its data.
ENTRY_OVERHEAD :: 16;

// The first record of the shared memory region: it identifies the channel and says how the rest is laid out.
//
// `magic` and `version` mark a valid channel (checked on every call; a region that fails the check reads as corrupt).
// `reader_status` and `writer_status` say whether each end is `DISCONNECTED`, `PAUSED` or `ACTIVELY_*`: a new channel has an
// active reader and a disconnected writer. The offsets locate the OS-specific header, the queue cursors and the message
// data inside the region. `full_memory_region_size_in_bytes` is the size of the whole mapping and `data_size_in_bytes` the
// capacity of the message ring, always a multiple of 8. The fields are shared with the other process: read them, but do not write them.
Region_Header :: struct {
    magic: u32;
    version: u32;
    reader_status: enum s32 {
        DISCONNECTED :: 0;
        PAUSED :: 1;
        ACTIVELY_READING :: 2;
    };
    writer_status: enum s32 {
        DISCONNECTED :: 0;
        PAUSED :: 1;
        ACTIVELY_WRITING :: 2;
    };
    offset_to_os_specific_header: u32;
    offset_to_message_queue_header: u32;
    offset_to_message_data: u32;
    full_memory_region_size_in_bytes: s64;
    data_size_in_bytes: s64;
}

// The second record of the region, at a fixed offset after the `Region_Header`; it holds the channel marker the other end checks.
Region_Native_Tag :: struct {
    magic: u32;
}

// What the reader keeps for the operating system: the file descriptor of the shared-memory object on Unix targets, the mapping
// handle on Windows. Only `reader_release_channel` should close it.
Reader_Native :: struct {
    #if OS == .WINDOWS mapping: Channel_Native.HANDLE;
    else shm: s32;
}

// What the writer keeps for the operating system: the file descriptor of the shared-memory object on Unix targets, the mapping
// handle on Windows. Only `writer_disconnect` should close it.
Writer_Native :: struct {
    #if OS == .WINDOWS mapping: Channel_Native.HANDLE;
    else shm: s32;
}

// The two cursors of the message ring, in bytes counted from the start of the channel's life: `read_cursor` is how much the
// reader has finished with and `write_cursor` how much the writer has committed. They only grow; the position in the ring is the
// cursor modulo `data_size_in_bytes`, and `write_cursor - read_cursor` is what is waiting. They sit in different cache lines.
// Get the record with `ring_cursors`.
Ring_Cursors :: struct {
    read_cursor: s64;
    pad: [56] u8 = ---;
    write_cursor: s64;
}

// Space in the ring that the writer has claimed with `writer_reserve_message` and not committed yet.
//
// Write the message through `user_write_pointer`, as many bytes as were asked for, then pass the record to
// `writer_commit_message`. The rest of the fields are the channel's bookkeeping and must be left as they are. Only one
// reservation can be open at a time: reserving again before committing gives the same space.
Claimed_Entry :: struct(Channel: Type) {
    channel: *Channel;
    offset: s64;
    total_bytes: s64;
    user_write_pointer: *u8;
}

// The cursors of a channel, given its header: a pointer into the shared region, valid until the channel is released.
ring_cursors :: inline (header: *Region_Header) -> *Ring_Cursors {
    return cast(*Ring_Cursors) (cast(*u8) header + header.offset_to_message_queue_header);
}

#scope_file
#if OS == .WINDOWS Channel_Native :: #import "internal/bindings/windows-api/types";
