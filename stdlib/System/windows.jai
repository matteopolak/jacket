#import "Basic";

// Which processors [get_number_of_processors] counts: physical cores or logical threads, all of them or only the performance ones on hybrid chips.
Processor_Query_Type :: enum u8 {
    ALL_PHYSICAL :: 0;
    ALL_LOGICAL :: 1;
    PERFORMANCE_PHYSICAL :: 2;
    PERFORMANCE_LOGICAL :: 3;
}

// Returns the name of the current user and whether the lookup worked.
//
// ```jai
// name, ok := get_username();
// assert(!ok || name.count > 0);
// ```
// Sources: [@vasiltop/arabic, src/development.jai:55], [@sogocze/jails, build.jai:81], [@farzher/clipman, src/main.jai:320]
get_username :: () -> string, success: bool {
    capacity: u32 = 256;

    while true {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := capacity;
        if Windows_Api.GetUserNameW(buffer, *count) != 0 return temporary_text(buffer, cast(s64) count - 1);
        if Windows_Api.GetLastError() != ERROR_INSUFFICIENT_BUFFER || count <= capacity return "", false;

        capacity = count;
    }

    return "", false;
}

// Returns the home directory of `username`, or of the current user when it is empty, and whether the lookup worked.
//
// ```jai
// home, ok := get_home_directory();
// assert(!ok || home.count > 0);
// ```
// Sources: [@jblow-stream-2024-10-04-delivering-value-people, 0:43:49], [@davidcolson/photon, source/font.jai:85], [@davidcolson/ui, font.jai:85]
get_home_directory :: (username := "") -> string, success: bool {
    if username.count > 0 return account_profile(username);

    token: Windows_Api.HANDLE;
    if OpenProcessToken(Windows_Api.GetCurrentProcess(), 8, *token) == 0 return "", false;

    defer close_native_handle(token);
    capacity: u32;
    queried := GetUserProfileDirectoryW(token, null, *capacity);

    if queried == 0 && Windows_Api.GetLastError() != ERROR_INSUFFICIENT_BUFFER return "", false;

    while capacity > 0 {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := capacity;
        if GetUserProfileDirectoryW(token, buffer, *count) != 0 {
            length: s64;
            while length < capacity && buffer[length] != 0 length += 1;
            if length == capacity return "", false;
            return temporary_text(buffer, length);
        }

        if Windows_Api.GetLastError() != ERROR_INSUFFICIENT_BUFFER || count <= capacity return "", false;

        capacity = count;
    }

    return "", false;
}

// Returns the machine's host name, or an empty string if it cannot be read.
//
// ```jai
// assert(get_machinename().count > 0);
// ```
// Sources: [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:47:45]
get_machinename :: () -> string {
    capacity: u32 = 256;

    while true {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := capacity;
        if Windows_Api.GetComputerNameW(buffer, *count) != 0 {
            result, ok := temporary_text(buffer, count);
            assert(ok, "computer name conversion failed");
            return result;
        }

        assert(Windows_Api.GetLastError() == ERROR_BUFFER_OVERFLOW && count > capacity, "computer name lookup failed");
        capacity = count;
    }

    return "";
}

// Returns the full path of the running program, or an empty string if it cannot be found.
//
// ```jai
// assert(get_path_of_running_executable().count > 0);
// ```
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:18:32], [@max3a3/sdl3_jacket_jai, src/sdl-examples/example_common.jai:484], [@konnortimmons1297/code_searcher, code_search.jai:465]
get_path_of_running_executable :: () -> string {
    capacity: u32 = 256;

    while true {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := Windows_Api.GetModuleFileNameW(null, buffer, capacity);

        assert(count > 0, "executable path lookup failed");

        if count < capacity {
            result, ok := temporary_text(buffer, count);
            assert(ok, "executable path conversion failed");
            return result;
        }

        assert(capacity <= 0x3fffffff, "executable path exceeds supported size");
        capacity *= 2;
    }

    return "";
}

// Returns the last error code the operating system set: `errno` on Unix, `GetLastError` on Windows. Read it right after the call that failed.
//
// ```jai
// description := get_error_string(get_error_value());
// assert(description.count >= 0);
// ```
// Sources: [@rluba/hyperserve, module.jai:1824], [@rluba/wait_group, module.jai:580], [@pursche/wait_group, module.jai:763]
get_error_value :: inline () -> Windows_Api.OS_Error_Code #no_context {
    return cast(Windows_Api.OS_Error_Code) Windows_Api.GetLastError();
}

// Returns the system's message for an error code, such as "No such file or directory".
//
// ```jai
// assert(get_error_string(get_error_value()).count >= 0);
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 0:25:04], [@rluba/wait_group, module.jai:586], [@rluba/bureaucrat, example/example.jai:24]
get_error_string :: (error_code: Windows_Api.OS_Error_Code) -> string {
    buffer: *u16;
    count := Windows_Api.FormatMessageW(0x100 | 0x1000 | 0x200, null, error_code, 0, cast(*u16) *buffer, 0, null);

    defer if buffer release_local_memory(buffer);
    if count <= 0 return "";

    result, ok := temporary_text(buffer, count);
    if !ok return "";

    return result;
}

// Returns the last OS error code together with its message.
//
// ```jai
// code, message := get_error_value_and_string();
// assert(message.count >= 0);
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 2:05:34], [@rluba/wait_group, module.jai:78], [@gmoshkin/dotfiles, jai/aliases.jai:78]
get_error_value_and_string :: () -> (error_code: Windows_Api.OS_Error_Code, description: string) {
    code := cast(Windows_Api.OS_Error_Code) Windows_Api.GetLastError();
    return code, get_error_string(code);
}

// Returns a fast, monotonic tick count for timing short spans. Ticks are not seconds and the rate varies by machine, so compare readings only with each other.
//
// ```jai
// start := read_cpu_counter();
// stop := read_cpu_counter();
// assert(stop >= start);
// ```
// Sources: [@yanchith/editor, modules/Profiler/runtime.jai:51], [@ctzcs/jailib, core/devbuild/test_workspace.jai:1045], [@yanchith/jai-profiler, Profiler/runtime.jai:51]
read_cpu_counter :: inline () -> u64 {
    #if CPU == .X64 return rdtsc();
    else {
        value: Windows_Api.LARGE_INTEGER;
        assert(Windows_Api.QueryPerformanceCounter(*value) != 0, "performance counter query failed");
        return cast(u64) value.QuadPart;
    }
}

// How many processors of a kind the machine has.
//
// ```jai
// logical := get_number_of_processors(.ALL_LOGICAL);
// assert(logical >= get_number_of_processors(.ALL_PHYSICAL) && logical > 0);
// ```
// Sources: [@davidcolson/photon, source/async.jai:228], [@kujukuju/jaiparallel, module.jai:10], [@ivo-balbaert/the_way_to_jai, examples/31/31.5_num_threads.jai:5]
get_number_of_processors :: ($type: Processor_Query_Type = .PERFORMANCE_LOGICAL) -> count: s32 {
    bytes: u32;
    queried := Windows_Api.GetLogicalProcessorInformationEx(.RelationProcessorCore, null, *bytes);

    assert(queried != 0 || Windows_Api.GetLastError() == ERROR_INSUFFICIENT_BUFFER, "processor topology query failed");

    while bytes > 0 {
        memory := cast(*u8) alloc(bytes);

        defer free(memory);
        supplied := bytes;
        if Windows_Api.GetLogicalProcessorInformationEx(.RelationProcessorCore, cast(*Windows_Api.SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) memory, *supplied) == 0 {
            assert(Windows_Api.GetLastError() == ERROR_INSUFFICIENT_BUFFER && supplied > bytes, "processor topology query failed");
            bytes = supplied;
            continue;
        }

        assert(supplied <= bytes, "processor topology exceeds supplied buffer");

        offset: s64;
        best_class: u8;
        total: s64;
        fastest: s64;

        while offset < supplied {
            assert(cast(s64) supplied - offset >= 8, "truncated processor topology header");
            entry := cast(*Windows_Api.SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) (memory + offset);
            record_size := cast(s64) entry.Size;

            assert(record_size >= 32 && record_size <= cast(s64) supplied - offset, "invalid processor topology record");
            assert(entry.Relationship == .RelationProcessorCore, "unexpected processor relationship");
            groups := cast(s64) entry.Processor.GroupCount;

            assert(groups > 0 && groups <= (record_size - 32) / size_of(Windows_Api.GROUP_AFFINITY), "invalid processor affinity count");
            contribution: s64 = 1;

            #if type == .ALL_LOGICAL || type == .PERFORMANCE_LOGICAL {
                contribution = 0;
                masks := cast(*Windows_Api.GROUP_AFFINITY) *entry.Processor.GroupMask;

                for i: 0..groups - 1 {
                    bits := masks[i].Mask;
                    while bits != 0 {
                        contribution += 1;
                        bits &= bits - 1;
                    }
                }
            }

            total += contribution;
            efficiency := entry.Processor.EfficiencyClass;
            if efficiency > best_class {
                best_class = efficiency;
                fastest = 0;
            }

            if efficiency == best_class fastest += contribution;

            offset += record_size;
        }

        #if type == .PERFORMANCE_LOGICAL || type == .PERFORMANCE_PHYSICAL total = fastest;
        assert(total > 0 && total <= 0x7fffffff, "invalid processor count");

        return cast(s32) total;
    }

    assert(false, "empty processor topology");

    return 0;
}

#scope_file

ERROR_INSUFFICIENT_BUFFER :: 122;
ERROR_BUFFER_OVERFLOW :: 111;

Windows_Api :: #import "internal/bindings/windows-api";
Text :: #import "internal/files/windows-text";

advapi32 :: #system_library "advapi32"; @native(external)
userenv :: #system_library "userenv"; @native(external)
kernel32 :: #system_library "kernel32"; @native(external)
#if CPU == .X64 rdtsc :: () -> u64 #intrinsic;

OpenProcessToken :: (process: Windows_Api.HANDLE, access: u32, token: *Windows_Api.HANDLE) -> s32 #foreign advapi32;
GetUserProfileDirectoryW :: (token: Windows_Api.HANDLE, path: *u16, count: *u32) -> s32 #foreign userenv;
LookupAccountNameW :: (system: *u16, account: *u16, sid: *void, sid_bytes: *u32, domain: *u16, domain_chars: *u32, use: *s32) -> s32 #foreign advapi32;
ConvertSidToStringSidW :: (sid: *void, text: **u16) -> s32 #foreign advapi32;
RegOpenKeyExW :: (key: *void, name: *u16, options: u32, access: u32, result: **void) -> s32 #foreign advapi32;
RegQueryValueExW :: (key: *void, value: *u16, reserved: *u32, type: *u32, data: *u8, bytes: *u32) -> s32 #foreign advapi32;
RegCloseKey :: (key: *void) -> s32 #foreign advapi32; @FreesArgument
ExpandEnvironmentStringsW :: (source: *u16, destination: *u16, capacity: u32) -> u32 #foreign kernel32;

temporary_text :: (text: *u16, count: s64) -> string, bool {
    result, ok := Text.utf8_text(text, count);
    if !ok return "", false;
    defer free(result);
    return copy_temporary_string(result), true;
}

close_native_handle :: (handle: Windows_Api.HANDLE) {
    assert(Windows_Api.CloseHandle(handle) != 0, "native handle cleanup failed");
}

release_local_memory :: (memory: *void) {
    assert(Windows_Api.LocalFree(memory) == null, "native memory cleanup failed");
}

account_profile :: (username: string) -> string, bool {
    name := Text.utf16_path(username);

    defer free(name);
    if !name return "", false;

    sid_size: u32;
    domain_size: u32;
    use: s32;
    queried := LookupAccountNameW(null, name, null, *sid_size, null, *domain_size, *use);

    if queried == 0 && Windows_Api.GetLastError() != ERROR_INSUFFICIENT_BUFFER return "", false;

    sid := alloc(sid_size);

    defer free(sid);
    domain := cast(*u16) alloc((cast(s64) domain_size + 1) * 2);

    defer free(domain);
    if LookupAccountNameW(null, name, sid, *sid_size, domain, *domain_size, *use) == 0 return "", false;

    sid_text: *u16;
    if ConvertSidToStringSidW(sid, *sid_text) == 0 return "", false;

    defer release_local_memory(sid_text);
    sid_length: s64;
    while sid_text[sid_length] != 0 sid_length += 1;

    sid_utf8, encoded := Text.utf8_text(sid_text, sid_length);
    if !encoded return "", false;

    defer free(sid_utf8);
    key_name := Text.utf16_path(tprint("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProfileList\\%", sid_utf8));

    defer free(key_name);
    key: *void;
    if RegOpenKeyExW(cast(*void) cast(s64) -2147483646, key_name, 0, 0x20019, *key) != 0 return "", false;

    defer assert(RegCloseKey(key) == 0, "profile registry cleanup failed");
    value_name := Text.utf16_path("ProfileImagePath");

    defer free(value_name);
    bytes: u32;
    kind: u32;

    if RegQueryValueExW(key, value_name, null, *kind, null, *bytes) != 0 return "", false;
    if bytes % 2 != 0 || (kind != 1 && kind != 2) return "", false;

    value := cast(*u16) alloc(cast(s64) bytes + 2);

    defer free(value);
    capacity := bytes;
    if RegQueryValueExW(key, value_name, null, *kind, cast(*u8) value, *bytes) != 0 || bytes > capacity return "", false;

    value[bytes / 2] = 0;

    if kind == 1 {
        count: s64;
        while value[count] != 0 count += 1;
        return temporary_text(value, count);
    }

    if kind != 2 return "", false;

    needed := ExpandEnvironmentStringsW(value, null, 0);
    while needed > 0 {
        expanded := cast(*u16) alloc(cast(s64) needed * 2);

        defer free(expanded);
        count := ExpandEnvironmentStringsW(value, expanded, needed);
        if count == 0 return "", false;
        if count <= needed return temporary_text(expanded, cast(s64) count - 1);

        needed = count;
    }

    return "", false;
}
