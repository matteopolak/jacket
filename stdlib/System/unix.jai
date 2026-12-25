#import "Basic";

#import "internal/libc";

#scope_module
Processors :: #import "internal/system-info/processors";
#scope_export

// Returns a fast, monotonic tick count for timing short spans. Ticks are not seconds and the rate varies by machine, so compare readings only with each other.
//
// ```jai
// start := read_cpu_counter();
// stop := read_cpu_counter();
// assert(stop >= start);
// ```
#if CPU == .X64 {
    // Reads the x64 time-stamp counter.
    // Sources: [@yanchith/editor, modules/Profiler/runtime.jai:51], [@yanchith/jai-profiler, Profiler/runtime.jai:51]
    read_cpu_counter :: inline () -> u64 {
        return M64.rdtsc();
    }
} else {
    // Reads the raw monotonic clock as nanoseconds. Fails an assert when the clock cannot be read.
    // Sources: [@yanchith/editor, modules/Profiler/runtime.jai:51], [@yanchith/jai-profiler, Profiler/runtime.jai:51]
    read_cpu_counter :: inline () -> u64 {
        sampled: Posix_Api_Types.timespec;
        result := Posix_Api_Time.clock_gettime(cast(Posix_Api_Time.clockid_t) Posix_Api_Time.CLOCK_MONOTONIC_RAW, *sampled);

        if result != 0 {
            native_failure("raw monotonic counter query failed\n");
            assert(false, "raw monotonic counter query failed");
            return 0;
        }

        return cast(u64) sampled.tv_sec * 1000000000 + cast(u64) sampled.tv_nsec;
    }
}

// Returns the name of the current user and whether the lookup worked.
//
// ```jai
// name, ok := get_username();
// assert(!ok || name.count > 0);
// ```
// Sources: [@sogocze/jails, build.jai:81], [@farzher/clipman, src/main.jai:320]
get_username :: () -> string, success: bool {
    success, account := get_passwd_for_user();
    if !success || !account.pw_name return "", false;
    return temporary_copy(to_string(account.pw_name)), true;
}

// Returns the home directory of `username`, or of the current user when it is empty, and whether the lookup worked.
//
// ```jai
// home, ok := get_home_directory();
// assert(!ok || home.count > 0);
// ```
// Sources: [@jblow-stream-2024-10-04-delivering-value-people, 0:43:49], [@davidcolson/photon, source/font.jai:85], [@davidcolson/ui, font.jai:85]
get_home_directory :: (username := "") -> string, success: bool {
    success, account := get_passwd_for_user(username);
    if !success || !account.pw_dir return "", false;
    return temporary_copy(to_string(account.pw_dir)), true;
}

// Returns the machine's host name, or an empty string if it cannot be read.
//
// ```jai
// assert(get_machinename().count > 0);
// ```
// Sources: [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:47:45]
get_machinename :: () -> string {
    capacity: s64 = 256;

    while true {
        buffer := talloc_string(capacity);

        memset(buffer.data, 0, capacity);
        status := Posix_Api_Files.gethostname(buffer.data, cast(Posix_Api_Types.size_t) capacity);
        error := Posix_Api_Errno.errno();

        if status == 0 {
            length: s64;
            while length < capacity && buffer[length] != 0 length += 1;

            if length < capacity {
                buffer.count = length;
                return buffer;
            }
        } else if error != Posix_Api_Errno.ENAMETOOLONG {
            native_failure("machine-name lookup failed\n");
            return "";
        }

        assert(capacity <= 0x3fffffffffffffff);
        capacity *= 2;
    }

    return "";
}

// Returns the full path of the running program, or an empty string if it cannot be found.
//
// ```jai
// assert(get_path_of_running_executable().count > 0);
// ```
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:18:32], [@konnortimmons1297/code_searcher, code_search.jai:465], [@orangelightning219/jai-modules, assimp/generate.jai:22]
get_path_of_running_executable :: () -> string {
    #if OS == .MACOS || OS == .IOS {
        required: u32 = 1;
        initial: u8;

        if c_executable_path(*initial, *required) == 0 return temporary_copy(to_string(*initial));

        while true {
            if required == 0 {
                native_failure("executable path has invalid size\n");
                return "";
            }

            buffer := talloc_string(cast(s64) required);
            supplied := required;

            if c_executable_path(buffer.data, *supplied) == 0 {
                buffer.count = c_style_strlen(buffer.data);
                return buffer;
            }

            if supplied <= required {
                native_failure("executable-path lookup failed\n");
                return "";
            }

            required = supplied;
        }
    } else {
        capacity: s64 = 256;
        path := temp_c_string("/proc/self/exe");

        while true {
            buffer := talloc_string(capacity);
            count := Posix_Api_Files.readlink(path, buffer.data, cast(Posix_Api_Types.size_t) capacity);

            if count < 0 {
                native_failure("executable-path lookup failed\n");
                return "";
            }

            if count < capacity {
                buffer.count = count;
                return buffer;
            }

            assert(capacity <= 0x3fffffffffffffff);
            capacity *= 2;
        }
    }

    return "";
}

// How many processors of a kind the machine has. Linux tells the kinds apart in `/sys`: where that is missing, as in some
// containers or when code for Linux runs at compile time on another system, every online processor counts.
//
// ```jai
// logical := get_number_of_processors(.ALL_LOGICAL);
// assert(logical >= get_number_of_processors(.ALL_PHYSICAL) && logical > 0);
// ```
// Sources: [@davidcolson/photon, source/async.jai:228], [@kujukuju/jaiparallel, module.jai:10], [@ivo-balbaert/the_way_to_jai, examples/31/31.5_num_threads.jai:5]
get_number_of_processors :: ($type: Processors.Processor_Kind = .PERFORMANCE_LOGICAL) -> count: s32 {
    #if OS == .MACOS || OS == .IOS {
        name := "hw.logicalcpu";

        #if type == .ALL_PHYSICAL || type == .PERFORMANCE_PHYSICAL name = "hw.physicalcpu";

        #if type == .PERFORMANCE_PHYSICAL || type == .PERFORMANCE_LOGICAL {
            performance := "hw.perflevel0.logicalcpu";
            #if type == .PERFORMANCE_PHYSICAL performance = "hw.perflevel0.physicalcpu";
            performance_count, performance_found := query_count(performance);
            if performance_found return performance_count;
        }

        value, found := query_count(name);
        if found return value;

        native_failure("processor-count lookup failed\n");

        return 0;
    } else {
        #if type != .ALL_LOGICAL {
            count, success := Linux_Processors.count_processors("/sys", type);
            if success return count;
        }

        online := Posix_Api_Files.sysconf(Posix_Api_Files._SC_NPROCESSORS_ONLN);

        if online <= 0 || online > 0x7fffffff {
            native_failure("processor-count lookup failed\n");
            return 0;
        }

        return cast(s32) online;
    }
}

// Returns the system's message for an error code, such as "No such file or directory".
//
// ```jai
// assert(get_error_string(get_error_value()).count >= 0);
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 0:25:04], [@rluba/wait_group, module.jai:586], [@rluba/bureaucrat, example/example.jai:24]
get_error_string :: (error_code: Posix_Api_Errno.OS_Error_Code) -> string {
    description := c_strerror(cast(s32) error_code);
    if !description return "";
    return temporary_copy(to_string(description));
}

// Returns the last OS error code together with its message.
//
// ```jai
// code, message := get_error_value_and_string();
// assert(message.count >= 0);
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 2:05:34], [@rluba/wait_group, module.jai:78], [@gmoshkin/dotfiles, jai/aliases.jai:78]
get_error_value_and_string :: () -> (error_code: Posix_Api_Errno.OS_Error_Code, description: string) {
    code := Posix_Api_Errno.errno();
    return code, get_error_string(code);
}

// Returns the user database entry for `username`, or for the current user when it is empty. Linux and Android only.
// Sources: [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:56:09]
get_passwd_for_user :: (username := "") -> (success: bool, p: Posix_Api_Users.passwd) {
    name := temp_c_string(username);
    size := Posix_Api_Files.sysconf(Posix_Api_Files._SC_GETPW_R_SIZE_MAX);

    if size < 1 size = 1024;

    while true {
        buffer := cast(*u8) talloc(size);
        account: Posix_Api_Users.passwd;
        found: *Posix_Api_Users.passwd;
        error: s32;

        if username.count == 0 error = Posix_Api_Users.getpwuid_r(Posix_Api_Files.getuid(), *account, buffer, cast(Posix_Api_Types.size_t) size, *found);
        else error = Posix_Api_Users.getpwnam_r(name, *account, buffer, cast(Posix_Api_Types.size_t) size, *found);
        if error == 0 return found != null, account;

        if error != cast(s32) Posix_Api_Errno.ERANGE {
            Posix_Api_Set_Errno.set_errno(cast(Posix_Api_Errno.OS_Error_Code) error);
            return false, .{};
        }

        assert(size <= 0x3fffffffffffffff);
        size *= 2;
    }

    return false, .{};
}

#scope_file
Posix_Api_Errno :: #import "internal/bindings/posix/errno";
Posix_Api_Set_Errno :: #import "internal/errno-write";
Posix_Api_Files :: #import "internal/bindings/posix/files";
Posix_Api_Time :: #import "internal/bindings/posix/time";
Posix_Api_Types :: #import "internal/bindings/posix/types";
Posix_Api_Users :: #import "internal/bindings/posix/users";
#if OS == .LINUX || OS == .ANDROID Linux_Processors :: #import "internal/system-info/linux-processors";

libc :: #system_library "libc"; @native(external)

native_failure :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
}

temporary_copy :: (source: string) -> string {
    result := talloc_string(source.count);
    memcpy(result.data, source.data, source.count);
    return result;
}

#if OS == .MACOS || OS == .IOS {
    Posix_Api_Platform :: #import "internal/bindings/posix/platform";

    c_executable_path :: Posix_Api_Platform._NSGetExecutablePath;
    c_sysctlbyname :: Posix_Api_Platform.sysctlbyname;

    query_count :: (name: string) -> s32, bool {
        value: s32;
        bytes: u64 = 4;
        status := c_sysctlbyname(temp_c_string(name), *value, *bytes, null, 0);
        return value, status == 0 && bytes == 4 && value > 0;
    }
}
