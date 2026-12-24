// The store: a log file on disk and an index of the live keys in memory.
//
// The log is the only durable state. Opening a store replays it from the start, so the index is
// always rebuilt from what is on disk, and the last record for a key wins. Deleted keys leave
// their records behind until `store_compact` rewrites the log.
//
// A store is not thread safe. The server runs on one scheduler thread, so it never needs to be.

// A live key and its value. The index owns both strings.
Item :: struct {
    key: string;
    value: string;
}

Store :: struct {
    path: string;
    log: F.Stream;
    index: Table(string, Item);

    // Bytes in the log, and how many records they hold, live or not.
    log_size: s64;
    log_records: s64;
    // What the live items alone would take: the size of the log after `store_compact`.
    live_bytes: s64;
}

Open_Status :: enum {
    // The log was read to its end.
    OK;
    // The log ended in a record that was never finished. It was cut off and the store is usable.
    RECOVERED;
    // A record before the end of the log fails its checksum. Nothing was changed on disk.
    CORRUPT;
    IO_ERROR;
}

Opened :: struct {
    status: Open_Status;
    // Records replayed.
    records: s64;
    // For `.RECOVERED`: how many bytes were cut off.
    dropped_bytes: s64;
    // For `.CORRUPT`: where the first bad record starts.
    bad_offset: s64;
}

Write_Status :: enum {
    OK;
    // `store_delete` of a key that is not there. Nothing is written.
    MISSING;
    // A key that `valid_key` refuses, or an oversized value.
    INVALID;
    IO_ERROR;
}

Compaction :: struct {
    ok: bool;
    bytes_before: s64;
    bytes_after: s64;
}

// Opens the log at `path`, creating it when it does not exist, and rebuilds the index from it.
// On `.CORRUPT` or `.IO_ERROR` the store is already closed again.
//
// A crash can leave half a record at the end of the log. Because every record is checksummed, the
// replay stops at the first one that is incomplete (or complete but wrong, when it is the last
// thing in the file: its bytes were only partly written) and truncates the log there, so the next
// append starts on a record boundary. A crash leaves nothing whole behind the record it cut off, so
// a bad record with more data after it, or with a whole record anywhere behind it (a damaged size
// can make a record seem to run past the end), is reported instead of silently dropping them.
store_open :: (store: *Store, path: string) -> Opened {
    store.* = .{};
    store.path = copy_string(path);

    opened: Opened;
    log, open_failure := F.open(path, .READ);

    // Only a missing log is an empty store: after any other failure `store_compact` would write
    // that emptiness over it.
    if F.failed(open_failure) && open_failure.error != .NOT_FOUND {
        opened.status = .IO_ERROR;
        store_close(store);

        return opened;
    }

    defer F.close(*log);

    // The log is read a part at a time, so its size does not matter. A part holds `count` bytes
    // of the file from `start` on, and `at` is the next record in it. It is filled again while a
    // whole record might not fit in what is left of it, so only the last part ends in a torn one.
    part := alloc_string(PART_SIZE);

    defer free(part);

    start := 0;
    count := 0;
    at := 0;
    ended := F.failed(open_failure);
    status := Decode_Status.OK;
    record: Record;

    while true {
        if !ended && count - at < LARGEST_RECORD {
            // A part is several records long, so what is kept does not overlap where it goes.
            memcpy(part.data, part.data + at, count - at);
            start += at;
            count -= at;
            at = 0;

            while !ended && count < part.count {
                got, read_failure := F.read(*log, .{ part.count - count, part.data + count });

                if F.failed(read_failure) {
                    opened.status = .IO_ERROR;
                    store_close(store);

                    return opened;
                }

                ended = got == 0;
                count += got;
            }
        }

        if at >= count break;

        record, status = decode_record(slice(part, 0, count), at);

        if status != .OK break;

        replay(store, record);
        store.log_records += 1;
        at += record.size;
    }

    opened.records = store.log_records;

    rest := slice(part, 0, count);
    torn := status == .TORN || (status == .BAD_CHECKSUM && ended && at + record.size == count);

    if torn && record_follows(rest, at) torn = false;

    if status != .OK && !torn {
        opened.status = .CORRUPT;
        opened.bad_offset = start + at;
        store_close(store);

        return opened;
    }

    if torn {
        opened.status = .RECOVERED;
        opened.dropped_bytes = count - at;

        if !cut_log(path, start + at) {
            opened.status = .IO_ERROR;
            store_close(store);

            return opened;
        }
    }

    store.log_size = start + at;

    if !open_log(store) {
        opened.status = .IO_ERROR;
        store_close(store);
    }

    return opened;
}

// Frees the index and closes the log. The store can be opened again afterwards.
store_close :: (store: *Store) {
    for store.index {
        free(it.key);
        free(it.value);
    }

    deinit(*store.index);

    F.close(*store.log);

    free(store.path);
    store.* = .{};
}

// The value of `key`, owned by the store: copy it before the next write.
store_get :: (store: *Store, key: string) -> string, bool {
    item := table_find_pointer(*store.index, key);

    if !item return "", false;

    return item.value, true;
}

// Sets `key` to `value`. The record is synced to the device before the index changes, so the
// index never holds a value the log would lose, even in a power cut.
store_put :: (store: *Store, key: string, value: string) -> Write_Status {
    if !valid_key(key) || value.count > MAX_VALUE_SIZE return .INVALID;
    if !append(store, .PUT, key, value) return .IO_ERROR;

    index_put(store, key, value);

    return .OK;
}

// Removes `key`. Deleting a key that is not there writes nothing.
store_delete :: (store: *Store, key: string) -> Write_Status {
    if !table_contains(*store.index, key) return .MISSING;
    if !append(store, .DELETE, key, "") return .IO_ERROR;

    index_remove(store, key);

    return .OK;
}

// The items whose key starts with `prefix`, in key order. The array is in temporary storage; the
// strings belong to the store, as with `store_get`.
store_scan :: (store: *Store, prefix: string) -> [] Item {
    items: [..] Item;
    items.allocator = temp;

    for store.index {
        if begins_with(it.key, prefix) array_add(*items, it);
    }

    quick_sort(items, (a: Item, b: Item) -> int {
        return compare_strings(a.key, b.key);
    });

    return items;
}

// Rewrites the log with one record for each live key, in key order, and swaps it in. The new log
// is built beside the old one and renamed over it, so a crash during compaction leaves either the
// old log or the new one, never a mixture. The new log is synced before the rename and the folder
// after it, so a power cut cannot bring back the old log once this returns. A leftover `.compact`
// file from a crash is overwritten by the next compaction.
store_compact :: (store: *Store) -> Compaction {
    result: Compaction;
    result.bytes_before = store.log_size;

    items := store_scan(store, "");
    rewritten := tprint("%.compact", store.path);
    out, opened := F.open(rewritten, .REPLACE);

    if F.failed(opened) return result;

    size := 0;
    written := true;

    for items {
        record := encode_record(.PUT, it.key, it.value);
        defer free(record);

        written = written && !F.failed(F.write_string(*out, record));
        size += record.count;
    }

    written = !F.failed(F.sync(*out)) && written;
    written = !F.failed(F.close(*out)) && written;

    if !written {
        F.erase(rewritten);

        return result;
    }

    F.close(*store.log);

    swapped := !F.failed(F.replace(rewritten, store.path)) && !F.failed(F.sync_directory(containing_folder(store.path)));

    if !swapped F.erase(rewritten);

    if swapped {
        store.log_size = size;
        store.log_records = items.count;
    }

    // The log is reopened either way: after a failed swap the old file is still the log.
    if !open_log(store) return result;

    result.ok = swapped;
    result.bytes_after = store.log_size;

    return result;
}

#scope_file

LARGEST_RECORD :: HEADER_SIZE + MAX_KEY_SIZE + MAX_VALUE_SIZE;
// How much of the log `store_open` holds at a time.
PART_SIZE :: 4 * LARGEST_RECORD;

// The folder `path` is in, for syncing a rename: "." for a bare file name.
containing_folder :: (path: string) -> string {
    folder := F.parent(path);

    return ifx folder.count then folder else ".";
}

open_log :: (store: *Store) -> bool {
    failure: F.Fs_Failure;

    store.log, failure = F.open(store.path, .APPEND);

    return !F.failed(failure);
}

// Whether a whole record with a matching checksum starts anywhere after `at`.
record_follows :: (log: string, at: s64) -> bool {
    for from: at + 1..log.count - HEADER_SIZE {
        _, status := decode_record(log, from);

        if status == .OK return true;
    }

    return false;
}

// Cuts the log to `kept` bytes, its valid prefix, and syncs the cut. The bytes before the cut are
// not touched, so a crash during recovery leaves the log with its torn tail, or without it, and
// the next open recovers again.
cut_log :: (path: string, kept: s64) -> bool {
    log, opened := F.open(path, .READ_WRITE);

    if F.failed(opened) return false;

    defer F.close(*log);

    return !F.failed(F.truncate(*log, kept)) && !F.failed(F.sync(*log));
}

append :: (store: *Store, kind: Record_Kind, key: string, value: string) -> bool {
    record := encode_record(kind, key, value);

    defer free(record);

    if F.failed(F.write_string(*store.log, record)) || F.failed(F.sync(*store.log)) {
        drop_unfinished_record(store);

        return false;
    }

    store.log_size += record.count;
    store.log_records += 1;

    return true;
}

// Cuts off what a failed append left behind, so that the next record does not land after half a
// one, which recovery would take for the end of the log. When that fails too the log stays closed
// and every later write fails.
drop_unfinished_record :: (store: *Store) {
    F.close(*store.log);

    if cut_log(store.path, store.log_size) open_log(store);
}

replay :: (store: *Store, record: Record) {
    if record.kind == .PUT index_put(store, record.key, record.value);
    else index_remove(store, record.key);
}

index_put :: (store: *Store, key: string, value: string) {
    item := table_find_pointer(*store.index, key);

    if item {
        store.live_bytes -= record_size(item.key, item.value);
        free(item.value);

        item.value = copy_string(value);
    } else {
        owned := copy_string(key);

        table_add(*store.index, owned, .{ owned, copy_string(value) });
    }

    store.live_bytes += record_size(key, value);
}

index_remove :: (store: *Store, key: string) {
    found, item := table_remove(*store.index, key);

    if !found return;

    store.live_bytes -= record_size(item.key, item.value);
    free(item.key);
    free(item.value);
}
