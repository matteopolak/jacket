// The platform half of `reader_create_channel`, which calls it: creates the shared-memory object (`shm_open` with `O_EXCL`
// on Unix, a file mapping on Windows), maps it and writes the header. Call `reader_create_channel` instead.
reader_create_channel_os_specific :: (name: string, bytes: s64) -> (success: bool, channel: Read_Channel) {
    reap_pending_cleanup();
    #assert size_of(Header) <= OFFSET_TO_HEADER_OS_SPECIFIC;
    #assert OFFSET_TO_MESSAGE_QUEUE_HEADER + size_of(Message_Queue_Header) <= OFFSET_TO_MESSAGE_DATA;
    if bytes < OFFSET_TO_MESSAGE_DATA + 32 return false, .{};

    registration := allocate_registration(name);
    if !registration return false, .{};

    complete := false;
    mapping: Windows_Api.HANDLE;
    view: *void;

    defer if !complete {
        registration.header = cast(*Header) view;
        registration.mapping = mapping;
        cleanup_failed_construction(registration);
    }

    wide, converted, _length := Utf8.utf8_to_wide(name);
    if !converted {
        log_create_failure("utf8_to_wide", 0);
        return false, .{};
    }

    defer free(wide);
    extent_bits := cast(u64) bytes;

    clear_last_error(0);
    mapping = Windows_Api.CreateFileMappingW(Windows_Api.INVALID_HANDLE_VALUE, null, Windows_Api.PAGE_READWRITE,
                                  cast,trunc(u32) (extent_bits >> 32), cast,trunc(u32) extent_bits, wide);
    code := cast(u32) Windows_Api.GetLastError();

    // A taken name is the caller's to handle; anything else is the system refusing.
    if !mapping {
        log_create_failure("CreateFileMappingW", code);
        return false, .{};
    }

    if code == Windows_Api.ERROR_ALREADY_EXISTS return false, .{};

    view = Windows_Api.MapViewOfFile(mapping, Windows_Api.FILE_MAP_ALL_ACCESS, 0, 0, 0);
    if !view {
        log_create_failure("MapViewOfFile", cast(u32) Windows_Api.GetLastError());
        return false, .{};
    }

    extent := mapped_extent(view);
    if extent < bytes {
        log_create_failure("VirtualQuery", cast(u32) Windows_Api.GetLastError());
        return false, .{};
    }

    memset(view, 0, bytes);
    header := cast(*Header) view;
    header.version = PROTOCOL_VERSION;
    header.reader_status = .ACTIVELY_READING;
    header.offset_to_os_specific_header = OFFSET_TO_HEADER_OS_SPECIFIC;
    header.offset_to_message_queue_header = OFFSET_TO_MESSAGE_QUEUE_HEADER;
    header.offset_to_message_data = OFFSET_TO_MESSAGE_DATA;
    header.full_memory_region_size_in_bytes = extent;
    header.data_size_in_bytes = (bytes - OFFSET_TO_MESSAGE_DATA) & ~cast(s64) 7;
    (cast(*Header_Os_Specific) (cast(*u8) view + OFFSET_TO_HEADER_OS_SPECIFIC)).magic = CHANNEL_WORD;
    registration.header = header;
    registration.mapping = mapping;
    registration.extent = extent;
    registration.reader = true;
    publish_registration(registration);
    store_atomic(*header.magic, cast(u32) CHANNEL_WORD);
    complete = true;

    return true, .{ header, .{ mapping } };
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
    reap_pending_cleanup();
    registration := allocate_registration(name);
    if !registration return false, .{};

    complete := false;
    mapping: Windows_Api.HANDLE;
    view: *void;

    defer if !complete {
        registration.header = cast(*Header) view;
        registration.mapping = mapping;
        cleanup_failed_construction(registration);
    }

    wide, converted, _length := Utf8.utf8_to_wide(name);
    if !converted return false, .{};

    defer free(wide);
    mapping = Windows_Api.OpenFileMappingW(Windows_Api.FILE_MAP_ALL_ACCESS, 0, wide);
    if !mapping {
        if !name_not_found_is_quiet || cast(u32) Windows_Api.GetLastError() != Windows_Api.ERROR_FILE_NOT_FOUND {
            context.logger("shared-memory writer open failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        }

        return false, .{};
    }

    view = Windows_Api.MapViewOfFile(mapping, Windows_Api.FILE_MAP_ALL_ACCESS, 0, 0, 0);
    if !view return false, .{};

    extent := mapped_extent(view);
    header := cast(*Header) view;

    if !valid_header(header, extent) || load_atomic(*header.reader_status) == .DISCONNECTED return false, .{};
    if !compare_and_swap(*header.writer_status, .DISCONNECTED, .ACTIVELY_WRITING) return false, .{};

    registration.header = header;
    registration.mapping = mapping;
    registration.extent = extent;
    publish_registration(registration);
    complete = true;

    return true, .{ header, .{ mapping } };
}

// Disconnects the writer: the channel marks the writer as gone, the mapping is closed and `channel.header` is cleared. Messages
// already committed stay readable by the reader. A new writer may then connect. Returns `false` for a writer that is not connected
// (including a second call) or if the system reports an error while unmapping or closing.
// Sources: [@paylanon/bbfov, main.jai:67]
writer_disconnect :: (channel: *Write_Channel) -> bool {
    return release_windows_channel(*channel.header, *channel.os_specific.mapping, false);
}

// Closes the reading end and removes the channel's name, so no writer can connect afterwards; a connected writer sees the
// reader as gone and its reserves fail. The mapping is closed and `channel.header` is cleared. Unread messages are lost.
// Returns `false` for a channel that is not open or if the system reports an error. Always call it, or the name stays taken on
// Unix targets until the system is restarted.
// Sources: [@paylanon/bbfov, main.jai:104], [@nick-celestin-zizic/joogle, codex_view/src/live_allocations.jai:338]
reader_release_channel :: (channel: *Read_Channel) -> bool {
    return release_windows_channel(*channel.header, *channel.os_specific.mapping, true);
}

#scope_file
#import "Basic";
Windows_Api :: #import "internal/bindings/windows-api";
Utf8 :: #import "Windows_Utf8";

kernel32 :: #system_library "kernel32"; @native(external)
clear_last_error :: (code: u32) #foreign kernel32 "SetLastError";

pending_cleanup: *Registration;

log_create_failure :: (call: string, code: u32) {
    context.logger(tprint("shared-memory channel create failed: % (error %)\n", call, code), context.logger_data, Log_Info.{ common_flags = .ERROR });
}

cleanup_failed_construction :: (record: *Registration) {
    if record.header && Windows_Api.UnmapViewOfFile(record.header) != 0 record.header = null;
    if record.mapping && Windows_Api.CloseHandle(record.mapping) != 0 record.mapping = null;

    if !record.header && !record.mapping {
        release_registration(record);
        return;
    }

    lock_registry();
    record.next = pending_cleanup;
    pending_cleanup = record;
    unlock_registry();
    log_cleanup();
}

reap_pending_cleanup :: () {
    lock_registry();
    record := pending_cleanup;

    pending_cleanup = null;
    unlock_registry();

    while record {
        next := record.next;
        record.next = null;
        cleanup_failed_construction(record);
        record = next;
    }
}

mapped_extent :: (view: *void) -> s64 {
    info: Windows_Api.MEMORY_BASIC_INFORMATION;
    if Windows_Api.VirtualQuery(view, *info, size_of(Windows_Api.MEMORY_BASIC_INFORMATION)) != size_of(Windows_Api.MEMORY_BASIC_INFORMATION) return -1;
    if info.BaseAddress != view || info.RegionSize > 0x7fffffffffffffff return -1;
    return cast(s64) info.RegionSize;
}

publish_registration :: (record: *Registration) {
    lock_registry();
    record.next = registrations;
    registrations = record;
    unlock_registry();
}

release_windows_channel :: (header: **Header, mapping: *Windows_Api.HANDLE, reader: bool) -> bool {
    reap_pending_cleanup();
    if !header.* && !mapping.* return false;

    lock_registry();
    previous: *Registration;
    record := registrations;

    while record && (record.header != header.* || record.mapping != mapping.* || record.reader != reader) {
        previous = record;
        record = record.next;
    }

    if !record {
        unlock_registry();
        return false;
    }

    if previous previous.next = record.next;
    else registrations = record.next;

    unlock_registry();

    if header.* {
        if reader store_atomic(*header.*.reader_status, type_of(header.*.reader_status).DISCONNECTED);
        else store_atomic(*header.*.writer_status, type_of(header.*.writer_status).DISCONNECTED);
        if Windows_Api.UnmapViewOfFile(header.*) != 0 header.* = null;
    }

    if mapping.* && Windows_Api.CloseHandle(mapping.*) != 0 mapping.* = null;

    record.header = header.*;
    record.mapping = mapping.*;

    if header.* || mapping.* {
        publish_registration(record);
        log_cleanup();
        return false;
    }

    release_registration(record);

    return true;
}
