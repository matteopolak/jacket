// Writes `items` as an archive into a new buffer, which the caller frees.
//
// Fails like [write_archive]; the buffer is then empty. The output is limited by
// `limits.max_archive`.
//
// ```jai
// items := Archive_Item.[.{ name = "notes/todo.txt", data = cast([] u8) "ship it" }];
// bytes, error := encode_archive(items, .ZIP);
// defer free(bytes.data);
// assert(error.kind == .NONE && bytes[0] == #char "P" && bytes[1] == #char "K");
// ```
encode_archive :: (items: [] Archive_Item, format: Archive_Format, limits := Archive_Limits.{}) -> [] u8, Archive_Error {
    buffer: Archive_Buffer;
    error := write_archive(Archive_Writer.{ data = *buffer, write_proc = buffer_write }, items, format, limits);

    if error.kind != .NONE {
        array_free(buffer.bytes);
        return .[], error;
    }

    return .{ buffer.bytes.count, buffer.bytes.data }, .{};
}

// Writes `items` as an archive to `writer`, in order and without seeking back.
//
// Every item is checked before anything is written: bad UTF-8 or a NUL in a name or link, a name with a
// trailing `/` that is not a folder, a payload on a non-file, a link in a ZIP, a special
// entry, and what the format cannot hold (a TAR link target over 100 bytes or a time outside
// ustar's, a ZIP name over 65535 bytes or a time after 2107) fail with `.INVALID` or
// `.UNSUPPORTED`, and the item limits of `limits` and a too long ZIP name with `.LIMIT`. Only the
// output can fail part way: past `limits.max_archive` with `.LIMIT`, and a writer that returns
// `false` with `.IO`, after part of the archive was written.
//
// A `.DEFLATE` item is compressed in memory first; `.TAR_GZIP` builds the whole TAR in memory. A
// ZIP entry over 4 GiB is written as ZIP64; `limits.zip64_from` lowers that cut-off.
//
// ```jai
// collect :: (data: *void, bytes: [] u8) -> bool {
//     builder := cast(*String_Builder) data;
//     append(builder, bytes.data, bytes.count);
//     return true;
// }
//
// builder: String_Builder;
// defer free_buffers(*builder);
// items := Archive_Item.[.{ name = "a.txt", data = cast([] u8) "hi" }];
// error := write_archive(.{ data = *builder, write_proc = collect }, items, .TAR);
// assert(error.kind == .NONE && builder_string_length(*builder) == 2048);
// ```
write_archive :: (writer: Archive_Writer, items: [] Archive_Item, format: Archive_Format, limits := Archive_Limits.{}) -> Archive_Error {
    if !valid_limits(limits) || items.count > limits.max_entries return problem(.LIMIT, "invalid limits or entry count");

    total: s64;
    metadata: s64;

    for items {
        if it.data.count < 0 || it.data.count > limits.max_entry || it.data.count > limits.max_total - total return problem(.LIMIT, "entry size limit", 0, it.name);
        if it.name.count > limits.max_metadata - metadata return problem(.LIMIT, "metadata limit", 0, it.name);

        metadata += it.name.count;
        if it.link.count > limits.max_metadata - metadata return problem(.LIMIT, "metadata limit", 0, it.name);

        metadata += it.link.count;
        total += it.data.count;
        if !Utf8.is_valid(cast([] u8) it.name) || !Utf8.is_valid(cast([] u8) it.link) return problem(.INVALID, "invalid UTF-8", 0, it.name);

        for c: it.name {
            if c == 0 return problem(.INVALID, "NUL in name", 0, it.name);
        }

        // A header's link field ends at the first NUL, which would cut the target short.
        for c: it.link {
            if c == 0 return problem(.INVALID, "NUL in link target", 0, it.name);
        }

        // Readers take a name ending in `/` for a folder (a ZIP marks folders no other way).
        if it.kind != .DIRECTORY && it.name.count && it.name[it.name.count - 1] == #char "/" return problem(.INVALID, "a name ending in / that is not a folder", 0, it.name);

        if it.kind != .FILE && it.data.count return problem(.INVALID, "non-file payload", 0, it.name);
        if it.kind == .OTHER return problem(.UNSUPPORTED, "special archive entry", 0, it.name);
        if format == .ZIP && (it.kind == .SYMLINK || it.kind == .HARDLINK) return problem(.UNSUPPORTED, "writing ZIP links", 0, it.name);
        if it.method != .STORED && it.method != .DEFLATE return problem(.UNSUPPORTED, "compression method", 0, it.name);

        // What the headers of the format cannot hold.
        if format == .ZIP {
            if it.name.count > 65535 return problem(.LIMIT, "ZIP name too long", 0, it.name);

            _, _, held := dos_date_time(it.mtime);
            if !held return problem(.UNSUPPORTED, "writing out-of-range ZIP mtime", 0, it.name);
        } else {
            if it.link.count > 100 return problem(.UNSUPPORTED, "writing long TAR linkpath", 0, it.name);
            if it.mtime < 0 || it.mtime > 0x1ffffffff return problem(.UNSUPPORTED, "writing out-of-range TAR mtime", 0, it.name);
        }
    }

    if format == .TAR_GZIP {
        tar, error := encode_archive(items, .TAR, limits);
        if error.kind != .NONE return error;

        defer free(tar.data);
        gzip := Deflate.deflate(tar, .GZIP);

        defer free(gzip.data);
        if gzip.count > limits.max_archive return problem(.LIMIT, "archive output limit");

        if !writer.write_proc(writer.data, gzip) return problem(.IO, "archive write failed");

        return .{};
    }

    w: Archive_Output;
    w.writer = writer;
    w.limit = limits.max_archive;
    if format == .ZIP return zip_write(*w, items, limits.zip64_from);

    return tar_write(*w, items);
}

#scope_module
Archive_Buffer :: struct {
    bytes: [..] u8;
}

Archive_Output :: struct {
    writer: Archive_Writer;
    at: s64;
    limit: s64;
    error: Archive_Error;
}

buffer_write :: (data: *void, bytes: [] u8) -> bool {
    b := cast(*Archive_Buffer) data;

    // Appending a slice doubles the capacity as needed, so encoding stays linear.
    array_add(*b.bytes, ..bytes);

    return true;
}

emit :: (w: *Archive_Output, b: [] u8) {
    if w.error.kind != .NONE return;

    if b.count > w.limit - w.at {
        w.error = problem(.LIMIT, "archive output limit", w.at);
        return;
    }

    if !w.writer.write_proc(w.writer.data, b) {
        w.error = problem(.IO, "archive write failed", w.at);
        return;
    }

    w.at += b.count;
}

put :: (b: [] u8, p: s64, value: u64, width: s64) {
    for 0..width - 1 b[p + it] = cast,trunc(u8) (value >> cast(u64) (8 * it));
}

zip_write :: (w: *Archive_Output, items: [] Archive_Item, zip64_from: s64) -> Archive_Error {
    from := cast(u64) zip64_from;
    central: Archive_Buffer;

    defer array_free(central.bytes);
    c := Archive_Output.{ writer = .{ data = *central, write_proc = buffer_write }, limit = w.limit };

    for items {
        packed: [] u8 = it.data;
        if it.method == .DEFLATE packed = Deflate.deflate(it.data, .RAW);

        defer {
            if it.method == .DEFLATE free(packed.data);
        }

        size := cast(u64) it.data.count;
        compressed := cast(u64) packed.count;
        offset := cast(u64) w.at;
        wide := size >= from || compressed >= from;
        wide_offset := offset >= from;
        crc := Deflate.crc32(it.data);
        date, time, _ := dos_date_time(it.mtime);
        // The extended timestamp holds whole seconds in 32 bits; 0 means the item has no time.
        stamped := it.mtime != 0 && it.mtime >= -0x8000_0000 && it.mtime <= 0x7fff_ffff;

        stamp: [9] u8;

        put(stamp, 0, 0x5455, 2);
        put(stamp, 2, 5, 2);
        put(stamp, 4, 1, 1);
        put(stamp, 5, cast,trunc(u64) it.mtime, 4);
        h: [30] u8;

        put(h, 0, 0x04034b50, 4);
        put(h, 4, ifx wide then 45 else 20, 2);
        // Bit 11: the name is UTF-8. The sizes are known here, so no data descriptor follows the data; a reader that
        // streams could not tell where a stored entry with one ends.
        put(h, 6, 0x800, 2);
        put(h, 8, cast(u64) it.method, 2);
        put(h, 10, time, 2);
        put(h, 12, date, 2);
        put(h, 14, cast(u64) crc, 4);
        put(h, 18, compressed, 4);
        put(h, 22, size, 4);
        put(h, 26, cast(u64) it.name.count, 2);

        put(h, 28, cast(u64) ((ifx wide then 20 else 0) + (ifx stamped then stamp.count else 0)), 2);

        if wide {
            put(h, 18, 0xffffffff, 4);
            put(h, 22, 0xffffffff, 4);
        }

        emit(w, h);
        emit(w, cast([] u8) it.name);

        if wide {
            x: [20] u8;

            put(x, 0, 1, 2);
            put(x, 2, 16, 2);
            put(x, 4, size, 8);
            put(x, 12, compressed, 8);
            emit(w, x);
        }

        if stamped emit(w, stamp);

        emit(w, packed);
        ch: [46] u8;

        put(ch, 0, 0x02014b50, 4);
        put(ch, 4, 0x32d, 2);
        put(ch, 6, ifx wide || wide_offset then 45 else 20, 2);
        put(ch, 8, 0x800, 2);
        put(ch, 10, cast(u64) it.method, 2);
        put(ch, 12, time, 2);
        put(ch, 14, date, 2);
        put(ch, 16, cast(u64) crc, 4);
        put(ch, 20, ifx wide then 0xffffffff else compressed, 4);
        put(ch, 24, ifx wide then 0xffffffff else size, 4);
        put(ch, 28, cast(u64) it.name.count, 2);
        extra_length: s64;
        if wide || wide_offset extra_length = 4 + (ifx wide then 16 else 0) + (ifx wide_offset then 8 else 0);

        put(ch, 30, cast(u64) (extra_length + (ifx stamped then stamp.count else 0)), 2);
        put(ch, 38, ifx it.kind == .DIRECTORY then 0x41ed0010 else 0x81a40000, 4);
        put(ch, 42, ifx wide_offset then 0xffffffff else offset, 4);
        emit(*c, ch);
        emit(*c, cast([] u8) it.name);

        if extra_length {
            x: [28] u8;

            put(x, 0, 1, 2);
            put(x, 2, cast(u64) extra_length - 4, 2);
            p: s64 = 4;

            if wide {
                put(x, p, size, 8);
                put(x, p + 8, compressed, 8);
                p += 16;
            }

            if wide_offset put(x, p, offset, 8);

            emit(*c, slice(x, 0, extra_length));
        }

        if stamped emit(*c, stamp);

        if w.error.kind != .NONE {
            w.error.entry = copy_string(it.name,, temp);
            return w.error;
        }

        if c.error.kind != .NONE {
            c.error.entry = copy_string(it.name,, temp);
            return c.error;
        }
    }

    start := cast(u64) w.at;

    emit(w, central.bytes);
    count := cast(u64) items.count;
    size := cast(u64) central.bytes.count;
    wide := start >= from || size >= from || count >= 65535;

    if wide {
        end := cast(u64) w.at;
        z: [56] u8;

        put(z, 0, 0x06064b50, 4);
        put(z, 4, 44, 8);
        put(z, 12, 45, 2);
        put(z, 14, 45, 2);
        put(z, 24, count, 8);
        put(z, 32, count, 8);
        put(z, 40, size, 8);
        put(z, 48, start, 8);
        emit(w, z);
        locator: [20] u8;

        put(locator, 0, 0x07064b50, 4);
        put(locator, 8, end, 8);
        put(locator, 16, 1, 4);
        emit(w, locator);
    }

    end: [22] u8;

    put(end, 0, 0x06054b50, 4);
    // With ZIP64 records the classic fields hold the all-ones marker, which sends a reader to them.
    put(end, 8, ifx wide then 65535 else count, 2);
    put(end, 10, ifx wide then 65535 else count, 2);
    put(end, 12, ifx wide then 0xffffffff else size, 4);
    put(end, 16, ifx wide then 0xffffffff else start, 4);
    emit(w, end);

    return w.error;
}

// `mtime` in seconds since 1970 as the DOS date and time of a ZIP header, in UTC and rounded down to even seconds. Times
// outside 1980 to 2107 take the nearest end; `held` is false after 2107. 0, no time, is the first day of 1980.
dos_date_time :: (mtime: s64) -> date: u64, time: u64, held: bool {
    // 1980-01-01 and 2108-01-01.
    FIRST :: 315532800;
    END :: 4354819200;

    if mtime < FIRST return 33, 0, true;

    at := min(mtime, END - 1);
    year, month, day := civil_date(at / 86400);
    seconds := at % 86400;
    date := cast(u64) (((year - 1980) << 9) | (month << 5) | day);
    time := cast(u64) (((seconds / 3600) << 11) | ((seconds / 60 % 60) << 5) | ((seconds % 60) / 2));

    return date, time, mtime < END;
}

// The Gregorian date `days` after 1970-01-01, for `days` of 0 or more. Counting years from March puts the leap day last.
civil_date :: (days: s64) -> year: s64, month: s64, day: s64 {
    since := days + 719468;
    era := since / 146097;
    of_era := since - era * 146097;
    year_of_era := (of_era - of_era / 1460 + of_era / 36524 - of_era / 146096) / 365;
    of_year := of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    march_month := (5 * of_year + 2) / 153;
    day := of_year - (153 * march_month + 2) / 5 + 1;
    month := ifx march_month < 10 then march_month + 3 else march_month - 9;
    year := year_of_era + era * 400 + (ifx month <= 2 then 1 else 0);

    return year, month, day;
}

// The days from 1970-01-01 to a date of 1980 or later.
civil_days :: (year: s64, month: s64, day: s64) -> s64 {
    y := year - (ifx month <= 2 then 1 else 0);
    year_of_era := y % 400;
    march_month := ifx month > 2 then month - 3 else month + 9;
    of_year := (153 * march_month + 2) / 5 + day - 1;
    of_era := year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;

    return y / 400 * 146097 + of_era - 719468;
}

// Seconds since 1970 of a ZIP header's date and time read as UTC; 0 for no time (a zero date, one that names no month or
// day, or the first day of 1980 at midnight, which is what writers put for none).
dos_unix_time :: (date: u16, time: u16) -> s64 {
    month := cast(s64) ((date >> 5) & 15);
    day := cast(s64) (date & 31);

    if month < 1 || month > 12 || day < 1 || (date == 33 && time == 0) return 0;

    days := civil_days(1980 + cast(s64) (date >> 9), month, day);

    return days * 86400 + cast(s64) (time >> 11) * 3600 + cast(s64) ((time >> 5) & 63) * 60 + cast(s64) (time & 31) * 2;
}

octal :: (h: [] u8, at: s64, width: s64, value: u64) {
    n := value;

    for < i: 0..width - 2 {
        h[at + i] = cast(u8) (48 + (n & 7));
        n >>= 3;
    }
}

tar_header :: (w: *Archive_Output, name: string, link: string, size: s64, mtime: s64, kind: u8, mode: u32 = 0) {
    h: [512] u8;
    if name.count memcpy(h.data, name.data, min(name.count, 100));

    octal(h, 100, 8, ifx mode then mode else 420);
    octal(h, 108, 8, 0);
    octal(h, 116, 8, 0);
    octal(h, 124, 12, cast(u64) size);
    octal(h, 136, 12, cast(u64) max(mtime, 0));
    for 148..155 h[it] = 32;

    h[156] = kind;
    if link.count memcpy(h.data + 157, link.data, min(link.count, 100));

    memcpy(h.data + 257, "ustar\0".data, 6);
    memcpy(h.data + 263, "00".data, 2);
    sum: u64;
    for h sum += cast(u64) it;

    octal(h, 148, 7, sum);
    h[155] = 32;
    emit(w, h);
}

pax_record :: (builder: *String_Builder, key: string, value: string) {
    length := key.count + value.count + 3;

    while true {
        digits := tprint("%", length).count;
        next := key.count + value.count + 3 + digits;
        if next == length break;
        length = next;
    }

    print(builder, "% %=%\n", length, key, value);
}

tar_write :: (w: *Archive_Output, items: [] Archive_Item) -> Archive_Error {
    zero: [1024] u8;

    for items {
        pax: String_Builder;

        defer free_buffers(*pax);
        if it.name.count > 100 pax_record(*pax, "path", it.name);
        if it.data.count > 0x1ffffffff pax_record(*pax, "size", tprint("%", it.data.count));

        if builder_string_length(*pax) {
            text := builder_to_string(*pax);

            defer free(text);
            tar_header(w, "PaxHeader", "", text.count, 0, #char "x");
            emit(w, cast([] u8) text);
            emit(w, slice(zero, 0, (512 - text.count % 512) % 512));
        }

        kind := ifx it.kind == .DIRECTORY then #char "5" else ifx it.kind == .SYMLINK then #char "2" else ifx it.kind == .HARDLINK then #char "1" else #char "0";

        mode := it.mode & 0xFFF;

        if !mode && it.kind == .DIRECTORY mode = 493; // 0o755: without the search bit nothing inside can be opened

        tar_header(w, it.name, it.link, ifx it.data.count > 0x1ffffffff then 0 else it.data.count, it.mtime, cast(u8) kind, mode);
        emit(w, it.data);
        emit(w, slice(zero, 0, (512 - it.data.count % 512) % 512));

        if w.error.kind != .NONE {
            w.error.entry = copy_string(it.name,, temp);
            return w.error;
        }
    }

    emit(w, zero);

    return w.error;
}
