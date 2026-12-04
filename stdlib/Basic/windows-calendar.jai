#if OS == .WINDOWS {
    // Converts `at` to calendar fields in `time_zone`, which is `.UTC` or `.LOCAL`.
    //
    // Logs an error and returns an empty `Calendar_Time` when `at` is outside the range Windows can represent.
    // Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:58:30], [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 1:48:59], [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 1:30:04]
    to_calendar :: (at: Apollo_Time, time_zone := Time_Zone.UTC) -> Calendar_Time {
        if time_zone != .UTC && time_zone != .LOCAL return calendar_failure("invalid calendar time zone", time_zone);

        ft, valid := to_filetime(at);
        if !valid return calendar_failure("Apollo timestamp is outside Windows calendar range", time_zone);

        utc: Calendar_Windows.SYSTEMTIME;
        if Calendar_Windows.FileTimeToSystemTime(*ft, *utc) == 0 return calendar_failure("Windows calendar conversion failed", time_zone);

        native := utc;

        if time_zone == .LOCAL {
            if utc_to_local(null, *utc, *native) == 0 return calendar_failure("Windows local calendar conversion failed", time_zone);
        }

        return .{ cast(s32) native.wYear, cast(s8) (native.wMonth - 1), cast(s8) (native.wDay - 1),
                  cast(s8) native.wDayOfWeek, cast(s8) native.wHour, cast(s8) native.wMinute,
                  cast(s8) native.wSecond, cast(s16) native.wMilliseconds, time_zone };
    }

    // The `Apollo_Time` for a `Calendar_Time`; the reverse of `to_calendar`.
    // Sources: [@cooldove/jl, src/main.jai:225], [@rluba/jai-date, module.jai:94], [@dsvdiniz/habit-tracker, habit-tracker.jai:83]
    calendar_to_apollo :: (ct: Calendar_Time) -> Apollo_Time {
        FIRST_SYSTEMTIME_YEAR :: 1601;
        LAST_SYSTEMTIME_YEAR :: 30827;
        MAX_MONTH_INDEX :: 11;
        MAX_DAY_INDEX :: 30;
        MAX_HOUR :: 23;
        MAX_MINUTE :: 59;
        MAX_SECOND :: 59;
        MAX_MILLISECOND :: 999;

        if ct.year < FIRST_SYSTEMTIME_YEAR || ct.year > LAST_SYSTEMTIME_YEAR return windows_calendar_input_failure();
        if ct.month_starting_at_0 < 0 || ct.month_starting_at_0 > MAX_MONTH_INDEX return windows_calendar_input_failure();
        if ct.day_of_month_starting_at_0 < 0 || ct.day_of_month_starting_at_0 > MAX_DAY_INDEX return windows_calendar_input_failure();
        if !Calendar_Date.valid_date(ct.year, ct.month_starting_at_0, ct.day_of_month_starting_at_0) return windows_calendar_input_failure();
        if ct.hour < 0 || ct.hour > MAX_HOUR || ct.minute < 0 || ct.minute > MAX_MINUTE return windows_calendar_input_failure();
        if ct.second < 0 || ct.second > MAX_SECOND || ct.millisecond < 0 || ct.millisecond > MAX_MILLISECOND return windows_calendar_input_failure();
        if ct.time_zone != .UTC && ct.time_zone != .LOCAL return windows_calendar_input_failure();

        native: Calendar_Windows.SYSTEMTIME;
        native.wYear = cast(u16) ct.year;
        native.wMonth = cast(u16) (cast(s32) ct.month_starting_at_0 + 1);
        native.wDay = cast(u16) (cast(s32) ct.day_of_month_starting_at_0 + 1);
        native.wHour = cast(u16) ct.hour;
        native.wMinute = cast(u16) ct.minute;
        native.wSecond = cast(u16) ct.second;
        native.wMilliseconds = cast(u16) ct.millisecond;
        ft: Calendar_Windows.FILETIME;
        // Validate the wall-clock fields as a Gregorian date before zone mapping.
        if Calendar_Windows.SystemTimeToFileTime(*native, *ft) == 0 return windows_calendar_input_failure();

        if ct.time_zone == .LOCAL {
            utc: Calendar_Windows.SYSTEMTIME;
            if local_to_utc(null, *native, *utc) == 0 return windows_calendar_input_failure();

            if Calendar_Windows.SystemTimeToFileTime(*utc, *ft) == 0 return windows_calendar_input_failure();
        }

        return filetime_to_apollo(ft);
    }
}

#scope_file
#if OS == .WINDOWS {
    Calendar_Windows :: #import "internal/bindings/windows-api";
    Calendar_Date :: #import "internal/time/gregorian";

    calendar_kernel32 :: #system_library "kernel32"; @native(external)
    // Official timezoneapi.h ABI; private completion, no new public binding.
    // The optional dynamic-zone pointer is opaque here: every caller passes null.
    utc_to_local :: (zone: *void, utc: *Calendar_Windows.SYSTEMTIME, local: *Calendar_Windows.SYSTEMTIME) -> s32 #foreign calendar_kernel32 "SystemTimeToTzSpecificLocalTimeEx";
    local_to_utc :: (zone: *void, local: *Calendar_Windows.SYSTEMTIME, utc: *Calendar_Windows.SYSTEMTIME) -> s32 #foreign calendar_kernel32 "TzSpecificLocalTimeToSystemTimeEx";

    windows_calendar_input_failure :: () -> Apollo_Time {
        report_time_failure("invalid Windows calendar conversion");
        return APOLLO_TIME_INVALID;
    }
}
