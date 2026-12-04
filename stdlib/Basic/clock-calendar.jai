#if OS == .MACOS || OS == .LINUX || OS == .ANDROID || OS == .WASM {
    // Converts a C `timespec` to an `Apollo_Time`.
    // Sources: [@gmoshkin/dotfiles, jai/modules/Process_Info/macos.jai:230]
    timespec_to_apollo :: (ts: Clock_Native.timespec) -> Apollo_Time {
        if ts.tv_nsec < 0 || ts.tv_nsec >= 1000000000 return APOLLO_TIME_INVALID;
        duration := add_clock_words(seconds_to_apollo(ts.tv_sec), nanoseconds_to_apollo(ts.tv_nsec));
        return add_clock_words(APOLLO_TIME_FOR_JAN_1_1970, duration);
    }

    // Converts an `Apollo_Time` to a C `timespec`. The second result is `false` when it does not fit.
    to_timespec :: (at: Apollo_Time) -> (ts: Clock_Native.timespec, success: bool) {
        if at.low == APOLLO_TIME_INVALID.low && at.high == APOLLO_TIME_INVALID.high return .{}, false;

        duration := subtract_clock_words(at, APOLLO_TIME_FOR_JAN_1_1970);
        seconds, valid := to_seconds(duration);

        if !valid return .{}, false;

        remainder := subtract_clock_words(duration, seconds_to_apollo(seconds));
        nanos, valid_nanos := to_nanoseconds(remainder);

        if !valid_nanos return .{}, false;

        // timespec uses floor seconds, unlike duration-to-integer truncation.
        if remainder.high < 0 {
            if seconds == -9223372036854775808 return .{}, false;

            seconds -= 1;
            positive_remainder := add_clock_words(remainder, seconds_to_apollo(1));

            nanos, valid_nanos = to_nanoseconds(positive_remainder);
            if !valid_nanos return .{}, false;
        }

        result: Clock_Native.timespec;
        result.tv_sec = seconds;
        result.tv_nsec = cast(type_of(result.tv_nsec)) nanos;

        return result, true;
    }

    // The current wall-clock time. This is the clock the computer's owner can set, so it can jump; use `current_time_monotonic`
    // to measure how long something took. Returns `APOLLO_TIME_INVALID` if the system cannot say.
    //
    // ```jai
    // now := current_time_consensus();
    // assert(compare_apollo_times(now, APOLLO_TIME_INVALID) != 0);
    // ```
    // Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:32:11], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:23:01], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:45:30]
    current_time_consensus :: () -> Apollo_Time {
        value: Clock_Native.timespec;
        status := Clock_Native.clock_gettime(cast(Clock_Native.clockid_t) Clock_Native.CLOCK_REALTIME, *value);

        if status != 0 {
            report_time_failure("realtime clock query failed");
            return APOLLO_TIME_INVALID;
        }

        return timespec_to_apollo(value);
    }

    // A clock that only moves forward and is not affected by the user changing the date. Its zero is arbitrary, so only
    // differences mean anything. Use it for timing.
    //
    // ```jai
    // start := current_time_monotonic();
    // stop := current_time_monotonic();
    // assert(compare_apollo_times(stop, start) >= 0);
    // ```
    // Sources: [@valigo-2026-06-16-power-simplicity-jai, 0:11:32], [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:33:23], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:48:31]
    current_time_monotonic :: () -> Apollo_Time {
        value: Clock_Native.timespec;
        status := Clock_Native.clock_gettime(cast(Clock_Native.clockid_t) Clock_Native.CLOCK_MONOTONIC, *value);

        if status != 0 {
            report_time_failure("monotonic clock query failed");
            return APOLLO_TIME_INVALID;
        }

        return add_clock_words(seconds_to_apollo(value.tv_sec), nanoseconds_to_apollo(value.tv_nsec));
    }

    // Breaks `at` into year, month, day and time of day.
    //
    // ```jai
    // ct := to_calendar(APOLLO_TIME_FOR_JAN_1_1970);
    // assert(ct.year == 1970 && ct.hour == 0);
    // ```
    //
    // - time_zone: `.UTC`, or `.LOCAL` for the computer's own time zone.
    // Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:58:30], [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 1:48:59], [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 1:30:04]
    to_calendar :: (at: Apollo_Time, time_zone := Time_Zone.UTC) -> Calendar_Time {
        TM_YEAR_BASE :: 1900;

        ts, valid := to_timespec(at);

        if !valid return calendar_failure("Apollo timestamp is outside native calendar range", time_zone);
        if time_zone != .UTC && time_zone != .LOCAL return calendar_failure("invalid calendar time zone", time_zone);

        broken: Clock_Native.tm;
        converted: *Clock_Native.tm;
        seconds: Clock_Native.time_t = ts.tv_sec;

        if time_zone == .UTC converted = Clock_Native.gmtime_r(*seconds, *broken);
        else converted = Clock_Native.localtime_r(*seconds, *broken);

        if !converted return calendar_failure("native calendar conversion failed", time_zone);

        year := cast(s64) broken.tm_year + TM_YEAR_BASE;

        if year < -2147483648 || year > 2147483647 return calendar_failure("calendar year overflows s32", time_zone);

        return .{ cast(s32) year, cast(s8) broken.tm_mon, cast(s8) (broken.tm_mday - 1),
                  cast(s8) broken.tm_wday, cast(s8) broken.tm_hour, cast(s8) broken.tm_min,
                  cast(s8) broken.tm_sec, cast(s16) (ts.tv_nsec / 1000000), time_zone };
    }

    // The `Apollo_Time` for a `Calendar_Time`; the reverse of `to_calendar`.
    //
    // ```jai
    // ct := to_calendar(seconds_to_apollo(1000000));
    // back := calendar_to_apollo(ct);
    // assert(to_seconds(back) == 1000000);
    // ```
    // Sources: [@cooldove/jl, src/main.jai:225], [@rluba/jai-date, module.jai:94], [@dsvdiniz/habit-tracker, habit-tracker.jai:83]
    calendar_to_apollo :: (ct: Calendar_Time) -> Apollo_Time {
        TM_YEAR_BASE :: 1900;

        year := cast(s64) ct.year - TM_YEAR_BASE;

        if year < -2147483648 || year > 2147483647 {
            context.logger("calendar year exceeds native tm range\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            return .{};
        }

        broken: Clock_Native.tm;
        broken.tm_year = cast(s32) year;
        broken.tm_mon = ct.month_starting_at_0;
        broken.tm_mday = cast(s32) ct.day_of_month_starting_at_0 + 1;
        broken.tm_hour = ct.hour;
        broken.tm_min = ct.minute;
        broken.tm_sec = ct.second;
        broken.tm_isdst = -1;
        seconds: Clock_Native.time_t;
        if ct.time_zone == .UTC seconds = Clock_Native.timegm(*broken);
        else seconds = Clock_Native.mktime(*broken);

        // Reviewed POSIX behavior delegates normalization/DST selection to libc.
        // Its error sentinel collides with the valid instant before the epoch.
        if seconds == -1 return .{};

        instant: Clock_Native.timespec;
        instant.tv_sec = seconds;

        return add_clock_words(timespec_to_apollo(instant), milliseconds_to_apollo(ct.millisecond));
    }
}

#scope_module
calendar_failure :: (message: string, time_zone: Time_Zone) -> Calendar_Time {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    return .{};
}
#scope_export

#scope_file
#if OS == .MACOS || OS == .LINUX || OS == .ANDROID Clock_Native :: #import "internal/bindings/posix-api";
#if OS == .WASM Clock_Native :: #import "internal/files/wasi-libc";

add_clock_words :: (a: Apollo_Time, b: Apollo_Time) -> Apollo_Time #no_aoc {
    low := a.low + b.low;
    high := cast,no_check(u64) a.high + cast,no_check(u64) b.high;
    if low < a.low high += 1;
    return .{ low, cast,no_check(s64) high };
}

subtract_clock_words :: (a: Apollo_Time, b: Apollo_Time) -> Apollo_Time #no_aoc {
    low := a.low - b.low;
    high := cast,no_check(u64) a.high - cast,no_check(u64) b.high;
    if a.low < b.low high -= 1;
    return .{ low, cast,no_check(s64) high };
}
