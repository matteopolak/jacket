#scope_module
#import "Basic";

#if OS == .WINDOWS {
    Profile_Windows :: #import "internal/bindings/windows-api/kernel";
} else #if OS == .MACOS || OS == .IOS || OS == .LINUX || OS == .ANDROID {
    Profile_POSIX_Time :: #import "internal/bindings/posix/time";
    Profile_POSIX_Types :: #import "internal/bindings/posix/types";
}

profile_clock_frequency :: () -> s64, bool {
    #if OS == .WINDOWS {
        frequency: s64;
        if !Profile_Windows.QueryPerformanceFrequency(*frequency) || frequency <= 0 {
            log_error("Iprof: native performance-counter frequency unavailable\n");
            return 0, false;
        }

        return frequency, true;
    } else #if OS == .MACOS || OS == .IOS || OS == .LINUX || OS == .ANDROID {
        return 1_000_000_000, true;
    } else {
        log_error("Iprof: no native profiling clock for this target\n");
        return 0, false;
    }
}

profile_clock_ticks :: () -> s64, bool {
    #if OS == .WINDOWS {
        count: s64;
        if !Profile_Windows.QueryPerformanceCounter(*count) || count < 0 {
            log_error("Iprof: native performance-counter read failed\n");
            return 0, false;
        }

        return count, true;
    } else #if OS == .MACOS || OS == .IOS || OS == .LINUX || OS == .ANDROID {
        time: Profile_POSIX_Types.timespec;
        if Profile_POSIX_Time.clock_gettime(cast(Profile_POSIX_Time.clockid_t) Profile_POSIX_Time.CLOCK_MONOTONIC, *time) != 0 {
            log_error("Iprof: native monotonic clock read failed\n");
            return 0, false;
        }

        maximum :: 0x7fffffffffffffff;
        frequency :: 1_000_000_000;

        if time.tv_sec < 0 || time.tv_nsec < 0 || time.tv_nsec >= frequency || time.tv_sec > maximum / frequency || (time.tv_sec == maximum / frequency && time.tv_nsec > maximum % frequency) {
            log_error("Iprof: native clock value is not representable\n");
            return 0, false;
        }

        return time.tv_sec * frequency + time.tv_nsec, true;
    } else {
        log_error("Iprof: no native profiling clock for this target\n");
        return 0, false;
    }
}
