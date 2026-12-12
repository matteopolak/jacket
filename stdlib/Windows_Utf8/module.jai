// Converts between UTF-8 strings and the UTF-16 strings Windows APIs take. Windows only; on
// other systems the module is empty.

#if OS == .WINDOWS {
    // Converts UTF-8 to a null-terminated UTF-16 string allocated with `context.allocator`.
    // `result_length_in_bytes` leaves out the terminator. An empty string gives null and success;
    // invalid input or a failed allocation gives null and failure.
    // Sources: [@jblow-stream-modern-c, 6:00:20], [@cooldove/jl, src/credential.jai:9], [@breush/lava-jai, modules/Crater/dwm.jai:18]
    utf8_to_wide :: (utf8: string) -> (result_data: *u16, success: bool, result_length_in_bytes: s32) {
        if utf8.count == 0 return null, true, 0;
        if utf8.count < 0 || utf8.count > 2147483647 || !utf8.data return null, false, 0;

        input_count := cast(s32) utf8.count;
        count := Windows_Api.MultiByteToWideChar(Windows_Api.CP_UTF8, 0, utf8.data, input_count, null, 0);

        if count <= 0 || count > 1073741823 return null, false, 0;

        bytes := cast(s64) count * 2;
        output := cast(*u16) B.alloc(bytes + 2);

        if !output return null, false, 0;

        written := Windows_Api.MultiByteToWideChar(Windows_Api.CP_UTF8, 0, utf8.data, input_count, output, count);
        if written != count {
            B.free(output);
            return null, false, 0;
        }

        output[count] = 0;

        return output, true, cast(s32) bytes;
    }

    // Converts UTF-8 to a null-terminated UTF-16 string allocated with `context.allocator`, or
    // returns null on failure. An empty string gives a terminator alone, never null.
    // Sources: [@luisthiamnye/butterytaskbar2, main.jai:138], [@colinbellino/jai-code-hot-reloading-example, library.jai:8], [@kujukuju/playdatejai, example/build.jai:631]
    utf8_to_wide_new :: (utf8: string) -> *u16 {
        wide, success, bytes := utf8_to_wide(utf8);
        if !success return null;

        units := cast(s64) bytes / 2;
        result := cast(*u16) B.alloc((units + 1) * 2);

        if !result return null;
        if wide memcpy(result, wide, units * 2);

        result[units] = 0;
        B.free(wide);

        return result;
    }

    // Converts UTF-16 to a UTF-8 string allocated with `context.allocator`, with a null byte after
    // its last character. Fails on null, empty or invalid input.
    //
    // - length: the number of `u16` units, or -1 to stop at the null terminator.
    // Sources: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:42:29], [@jblow-stream-2025-03-19-macrodata-refinement, 1:40:30], [@gufnz/jai, oldModules/File_Async/examples/count_lines_in_tree.jai:253]
    wide_to_utf8 :: (data: *u16, length: s32 = -1) -> (result: string, success: bool) {
        if !data || length == 0 || length < -1 return .{}, false;

        count := Windows_Api.WideCharToMultiByte(Windows_Api.CP_UTF8, 0, data, length, null, 0, null, null);
        if count <= 0 return .{}, false;

        capacity := cast(s64) count;
        if length != -1 capacity += 1;

        output := cast(*u8) B.alloc(capacity);
        if !output return .{}, false;

        written := Windows_Api.WideCharToMultiByte(Windows_Api.CP_UTF8, 0, data, length, output, count, null, null);
        if written != count {
            B.free(output);
            return .{}, false;
        }

        logical_count := cast(s64) written;
        if length == -1 logical_count -= 1;

        output[logical_count] = 0;

        return .{ logical_count, output }, true;
    }

    // Like `wide_to_utf8`, but returns the string alone: empty when the input is null, empty or
    // invalid.
    // Sources: [@luisthiamnye/butterytaskbar2, main.jai:242], [@onelivesleft/magispell, modules/Windows_Spell_Checker/module.jai:53], [@charlesastaylor/performance_monitoring_counters, Windows_Event_Tracing/module.jai:299]
    wide_to_utf8_new :: (data: *u16, length: s32 = -1) -> string {
        result, success := wide_to_utf8(data, length);
        if !success return "";

        return result;
    }
}

#scope_file
#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api";
    B :: #import "Basic";
}
