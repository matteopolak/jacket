// C ABI supplied by internal/wasi-runtime and the interpreter's sandbox. `declarations.jai` holds the functions and
// `stat_t` as wasi-libc's headers declare them; the records here have the Linux layouts those hosts fill in.
// Streams and directories are opaque: no host POSIX aggregate layout is assumed.
FILE :: struct {};
DIR :: struct {};

#import "internal/libc";
#load "declarations.jai";

#if size_of(*void) == 4 {
    size_t :: u32;
} else {
    size_t :: u64;
}

SEEK_SET :: 0;
SEEK_CUR :: 1;
SEEK_END :: 2;

OS_Error_Code :: s32;
ENOENT :: 2;
EINVAL :: 22;
ENOSYS :: 38;
EAFNOSUPPORT :: 97;

errno :: () -> OS_Error_Code {
    return c_errno_address().*;
}

set_errno :: (code: OS_Error_Code) {
    c_errno_address().* = code;
}

// The Linux x86-64 layout, which Wasi_Runtime and the interpreter's sandbox both fill in.
dirent :: struct {
    d_ino: u64;
    d_off: s64;
    d_reclen: u16;
    d_type: u8;
    d_name: [256] u8;
}

S_IFMT :: 0xF000;
S_IFDIR :: 0x4000;
S_IFLNK :: 0xA000;

S_ISDIR :: (mode: u32) -> bool {
    return mode & S_IFMT == S_IFDIR;
}

S_ISLNK :: (mode: u32) -> bool {
    return mode & S_IFMT == S_IFLNK;
}

ERANGE :: 34;

// CLOCK_REALTIME and CLOCK_MONOTONIC have the same numbers in WASI as in Linux.
clockid_t :: enum s32 {
    REALTIME :: 0;
    MONOTONIC :: 1;
}

CLOCK_REALTIME :: 0;
CLOCK_MONOTONIC :: 1;

timespec :: struct {
    tv_sec: time_t;
    tv_nsec: s64;
}

tm :: struct {
    tm_sec: s32;
    tm_min: s32;
    tm_hour: s32;
    tm_mday: s32;
    tm_mon: s32;
    tm_year: s32;
    tm_wday: s32;
    tm_yday: s32;
    tm_isdst: s32;
    tm_gmtoff: s64;
    tm_zone: *u8;
}

// Neither host has time zones, so local time is UTC and `mktime` is `timegm`. Out-of-range
// fields carry into the larger ones, as in C.
timegm :: (broken: *tm) -> time_t {
    year := cast(s64) broken.tm_year + TM_YEAR_BASE;
    month := cast(s64) broken.tm_mon;

    year += month / MONTHS_PER_YEAR;
    month %= MONTHS_PER_YEAR;
    if month < 0 {
        month += MONTHS_PER_YEAR;
        year -= 1;
    }

    // Days since 1970-01-01 of the first of the month, counting years from March 1 so the
    // leap day ends each year.
    if month < 2 year -= 1;

    era := ifx year >= 0 then year / YEARS_PER_ERA else (year - YEARS_PER_ERA - 1) / YEARS_PER_ERA;
    year_of_era := year - era * YEARS_PER_ERA;
    month_from_march := ifx month >= 2 then month - 2 else month + 10;
    day_of_year := (DAYS_PER_MARCH_CYCLE * month_from_march + 2) / MONTHS_PER_MARCH_CYCLE;
    day_of_era := year_of_era * DAYS_PER_YEAR + year_of_era / 4 - year_of_era / 100 + day_of_year;
    days := era * DAYS_PER_ERA + day_of_era - DAYS_FROM_YEAR_ZERO_TO_EPOCH + cast(s64) broken.tm_mday - 1;

    // 1970-01-01 was a Thursday.
    broken.tm_wday = cast(s32) ((days % 7 + 11) % 7);

    return days * SECONDS_PER_DAY + cast(s64) broken.tm_hour * SECONDS_PER_HOUR + cast(s64) broken.tm_min * 60 + broken.tm_sec;
}

mktime :: (broken: *tm) -> time_t {
    return timegm(broken);
}

#scope_file

TM_YEAR_BASE :: 1900;
MONTHS_PER_YEAR :: 12;
YEARS_PER_ERA :: 400;
DAYS_PER_ERA :: 146097;
DAYS_PER_YEAR :: 365;
DAYS_PER_MARCH_CYCLE :: 153;
MONTHS_PER_MARCH_CYCLE :: 5;
DAYS_FROM_YEAR_ZERO_TO_EPOCH :: 719468;
SECONDS_PER_DAY :: 86400;
SECONDS_PER_HOUR :: 3600;
