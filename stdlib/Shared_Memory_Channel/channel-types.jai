// The reading end of a channel, from `reader_create_channel`. It points at the shared region through `header`. Give it back with
// `reader_release_channel`; the pointer is not valid after that. Keep the record where it is while in use, and do not copy it for
// a second reader: a channel has exactly one reader.
// Sources: [@paylanon/bbfov, common.jai:19], [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:369]
Read_Channel :: struct {
    header: *Region_Header;
    os_specific: Reader_Native;
}

// The writing end of a channel, from `writer_connect`. It points at the shared region through `header`. Give it back with
// `writer_disconnect`. A channel has exactly one writer at a time.
// Sources: [@paylanon/bbfov, common.jai:20]
Write_Channel :: struct {
    header: *Region_Header;
    os_specific: Writer_Native;
}

// A message the reader has found with `reader_poll_for_message`: `user_read_pointer` and `user_read_bytes` give its payload,
// which is read in place in the shared region. Pass it to `reader_done_with_message` when finished, which frees the space for
// the writer; the payload must not be used afterwards. Messages arrive in the order they were committed.
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:38]
Read_Message :: struct {
    channel: *Read_Channel;
    offset: s64;
    total_bytes: s64;
    user_read_pointer: *u8;
    user_read_bytes: s64;
}

#scope_file
#import "internal/shared-memory";
