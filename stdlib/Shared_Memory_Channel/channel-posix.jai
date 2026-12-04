// The platform half of `reader_create_channel`, which calls it: creates the shared-memory object (`shm_open` with `O_EXCL`
// on Unix, a file mapping on Windows), maps it and writes the header. Call `reader_create_channel` instead.
reader_create_channel_os_specific :: (name: string, bytes: s64) -> (success: bool, channel: Read_Channel) {
    #assert size_of(Header) <= OFFSET_TO_HEADER_OS_SPECIFIC;
    #assert OFFSET_TO_MESSAGE_QUEUE_HEADER + size_of(Message_Queue_Header) <= OFFSET_TO_MESSAGE_DATA;
    if bytes < OFFSET_TO_MESSAGE_DATA + 32 return false, .{ os_specific = .{ shm = -1 } };

    registration := allocate_registration(name);
    if !registration return false, .{ os_specific = .{ shm = -1 } };

    completed := false;
    fd: s32 = -1;
    mapping: *void;
    extent := bytes;

    defer if !completed {
        if mapping && Posix_Api.munmap(mapping, cast(Posix_Api.size_t) extent) != 0 log_cleanup();

        if fd >= 0 {
            if Posix_Api.close(fd) != 0 log_cleanup();
            if Posix_Api.shm_unlink(registration.name.data) != 0 log_cleanup();
        }

        release_registration(registration);
    }

    fd = Posix_Api.shm_open(registration.name.data, Posix_Api.O_RDWR | Posix_Api.O_CREAT | Posix_Api.O_EXCL, cast(Posix_Api.mode_t) 384);
    if fd < 0 {
        // A taken name is the caller's to handle; anything else is the system refusing.
        if cast(s32) Posix_Api.errno() != Posix_Api.EEXIST log_create_failure("shm_open");
        return false, .{ os_specific = .{ shm = -1 } };
    }

    if Posix_Api.ftruncate(fd, bytes) != 0 {
        log_create_failure("ftruncate");
        return false, .{ os_specific = .{ shm = -1 } };
    }

    stat: Posix_Api.stat_t;
    if Posix_Api.fstat(fd, *stat) != 0 {
        log_create_failure("fstat");
        return false, .{ os_specific = .{ shm = -1 } };
    }

    if stat.st_size < bytes return false, .{ os_specific = .{ shm = -1 } };

    extent = stat.st_size;
    mapping = Posix_Api.mmap(null, cast(Posix_Api.size_t) extent, Posix_Api.PROT_READ | Posix_Api.PROT_WRITE, Posix_Api.MAP_SHARED, fd, 0);
    if mapping == Posix_Api.MAP_FAILED {
        log_create_failure("mmap");
        mapping = null;
        return false, .{ os_specific = .{ shm = -1 } };
    }

    memset(mapping, 0, bytes);
    header := cast(*Header) mapping;
    header.version = PROTOCOL_VERSION;
    header.reader_status = .ACTIVELY_READING;
    header.offset_to_os_specific_header = OFFSET_TO_HEADER_OS_SPECIFIC;
    header.offset_to_message_queue_header = OFFSET_TO_MESSAGE_QUEUE_HEADER;
    header.offset_to_message_data = OFFSET_TO_MESSAGE_DATA;
    header.full_memory_region_size_in_bytes = extent;
    header.data_size_in_bytes = (bytes - OFFSET_TO_MESSAGE_DATA) & ~cast(s64) 7;
    (cast(*Header_Os_Specific) (cast(*u8) header + OFFSET_TO_HEADER_OS_SPECIFIC)).magic = CHANNEL_WORD;
    registration.header = header;
    registration.fd = fd;
    registration.extent = extent;
    registration.reader = true;
    lock_registry();
    registration.next = registrations;
    registrations = registration;
    unlock_registry();
    store_atomic(*header.magic, cast(u32) CHANNEL_WORD);
    completed = true;

    return true, .{ header, .{ fd } };
}

// Connects to the channel called `name` as its writer and returns `(success, channel)`. Give the channel back with `writer_disconnect`.
//
// It fails when the channel does not exist yet, when it is not a valid channel, when its reader has gone, or when
// another writer is connected. A missing channel is logged as an error through `context.logger` unless
// `name_not_found_is_quiet` is `true`, which is meant for a writer that polls until the reader has started. After a
// `writer_disconnect` a new writer may connect. Uses `context.allocator` for a small record that `writer_disconnect` frees.
//
// ```jai,skip_on(wasm)
// name := tprint("jai-doc-%", to_nanoseconds(current_time_monotonic()));
//
// missing, nothing := writer_connect(name, name_not_found_is_quiet = true);
// assert(!missing); // no reader yet
//
// ok, reader := reader_create_channel(name, 512);
// assert(ok);
// connected, writer := writer_connect(name);
// assert(connected);
//
// second, other := writer_connect(name, name_not_found_is_quiet = true);
// assert(!second); // one writer at a time
//
// assert(writer_disconnect(*writer));
// connected, writer = writer_connect(name);
// assert(connected);
// assert(writer_disconnect(*writer));
// assert(reader_release_channel(*reader));
// ```
// Sources: [@paylanon/bbfov, main.jai:38]
writer_connect :: (name: string, name_not_found_is_quiet := false) -> (success: bool, channel: Write_Channel) {
    registration := allocate_registration(name);
    if !registration return false, .{ os_specific = .{ shm = -1 } };

    completed := false;

    defer if !completed release_registration(registration);
    fd := Posix_Api.shm_open(registration.name.data, Posix_Api.O_RDWR, cast(Posix_Api.mode_t) 0);
    if fd < 0 {
        if !name_not_found_is_quiet || cast(s32) Posix_Api.errno() != Posix_Api.ENOENT context.logger("shared-memory writer open failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false, .{ os_specific = .{ shm = -1 } };
    }

    mapping: *void;
    extent: s64;

    defer if !completed {
        if mapping && Posix_Api.munmap(mapping, cast(Posix_Api.size_t) extent) != 0 log_cleanup();
        if Posix_Api.close(fd) != 0 log_cleanup();
    }

    stat: Posix_Api.stat_t;
    if Posix_Api.fstat(fd, *stat) != 0 return false, .{ os_specific = .{ shm = -1 } };

    extent = stat.st_size;
    if extent < OFFSET_TO_MESSAGE_DATA + 32 return false, .{ os_specific = .{ shm = -1 } };

    mapping = Posix_Api.mmap(null, cast(Posix_Api.size_t) extent, Posix_Api.PROT_READ | Posix_Api.PROT_WRITE, Posix_Api.MAP_SHARED, fd, 0);
    if mapping == Posix_Api.MAP_FAILED {
        mapping = null;
        return false, .{ os_specific = .{ shm = -1 } };
    }

    header := cast(*Header) mapping;
    if !valid_header(header, extent) return false, .{ os_specific = .{ shm = -1 } };
    if load_atomic(*header.reader_status) == .DISCONNECTED return false, .{ os_specific = .{ shm = -1 } };

    connected := compare_and_swap(*header.writer_status, .DISCONNECTED, .ACTIVELY_WRITING);
    if !connected return false, .{ os_specific = .{ shm = -1 } };

    registration.header = header;
    registration.fd = fd;
    registration.extent = extent;
    lock_registry();
    registration.next = registrations;
    registrations = registration;
    unlock_registry();
    completed = true;

    return true, .{ header, .{ fd } };
}

// Disconnects the writer: the channel marks the writer as gone, the mapping is closed and `channel.header` is cleared. Messages
// already committed stay readable by the reader. A new writer may then connect. Returns `false` for a writer that is not connected
// (including a second call) or if the system reports an error while unmapping or closing.
// Sources: [@paylanon/bbfov, main.jai:67]
writer_disconnect :: (channel: *Write_Channel) -> bool {
    if !channel.header return false;

    record := remove_registration(channel.header, false);
    if !record return false;

    defer release_registration(record);
    header := record.header;

    store_atomic(*header.writer_status, type_of(header.writer_status).DISCONNECTED);
    unmapped := Posix_Api.munmap(header, cast(Posix_Api.size_t) record.extent) == 0;
    closed := Posix_Api.close(record.fd) == 0;

    if unmapped channel.header = null;
    if closed channel.os_specific.shm = -1;

    return unmapped && closed;
}

// Closes the reading end and removes the channel's name, so no writer can connect afterwards; a connected writer sees the
// reader as gone and its reserves fail. The mapping is closed and `channel.header` is cleared. Unread messages are lost.
// Returns `false` for a channel that is not open or if the system reports an error. Always call it, or the name stays taken on
// Unix targets until the system is restarted.
// Sources: [@paylanon/bbfov, main.jai:104], [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:338]
reader_release_channel :: (channel: *Read_Channel) -> bool {
    if !channel.header return false;

    record := remove_registration(channel.header, true);
    if !record return false;

    defer release_registration(record);
    header := channel.header;

    store_atomic(*header.reader_status, type_of(header.reader_status).DISCONNECTED);
    bytes := record.extent;
    unlinked := Posix_Api.shm_unlink(record.name.data) == 0;
    unmapped := Posix_Api.munmap(header, cast(Posix_Api.size_t) bytes) == 0;
    closed := Posix_Api.close(record.fd) == 0;

    if unmapped channel.header = null;
    if closed channel.os_specific.shm = -1;

    return unlinked && unmapped && closed;
}

#scope_file
#import "Basic";
Posix_Api :: #import "internal/bindings/posix-api";

// Logs, through `context.logger`, which system call refused to create a channel and its `errno`.
log_create_failure :: (call: string) {
    code := Posix_Api.errno();
    context.logger(tprint("shared-memory channel create failed: % (errno %)\n", call, code), context.logger_data, Log_Info.{ common_flags = .ERROR });
}
