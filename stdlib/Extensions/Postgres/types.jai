// Jai types for Postgres values that have no exact Jai counterpart.

// A value that may be SQL NULL. `null` is true for NULL, and `value` is then zero.
Nullable :: struct(T: Type) {
    value: T;
    null: bool;
}

// The value, or `default` when it is NULL.
//
// - n: the value, which may be NULL.
// - default: what to return for NULL.
or_else :: (n: Nullable($T), default: T) -> T {
    if n.null return default;
    return n.value;
}

// A non-null `Nullable` holding `value`.
//
// - value: what the `Nullable` holds.
some :: (value: $T) -> Nullable(T) {
    return .{ value = value };
}

// A `json` or `jsonb` document holding a `T`. `get` decodes it with the Json module's decoder for
// `T`, under the result's `json_options` and the query's `json` (json_options.jai); as a parameter
// it is encoded with `write_json`. `OPTIONS` is a `Json_Columns` entry's options (packed by
// `pack_json_options`), which the generated schema puts in the type; 0 says nothing.
// `write` lets a parameter passed as `Any` find its encoder, so leave it as it is. `Sql_Json(Json_Raw)`
// keeps the document undecoded: it is what a generated schema gives a json column nobody mapped.
Sql_Json :: struct(T: Type, OPTIONS: u32 = 0) {
    value: T;
    write: (value: *T, builder: *String_Builder) = (value: *T, builder: *String_Builder) {
        // Sql_Json(Json_Raw) is a column with no mapped type: its text goes out as it is.
        #if T == Json_Raw append(builder, value.text);
        else Json_Module.write_json(builder, value.*);
    };
}

// `value` as a `json`/`jsonb` parameter.
//
// - value: the document to encode.
json :: (value: $T) -> Sql_Json(T) {
    return .{ value = value };
}

// A `json` or `jsonb` document, undecoded: its text, which points into the result like any string.
// `decode_json` turns it into a `T` later. Also a parameter, sent as it is.
Json_Raw :: struct {
    text: string;
}

// Decodes a document into a `T`.
//
// - T: the type to decode into.
// - raw: the document.
// - options: decoding options for this call; the defaults leave the Json module's own.
decode_json :: ($T: Type, raw: Json_Raw, options := Json_Options.{}) -> T, Json_Module.Json_Error {
    value, error := Json_Module.from_json(T, raw.text, module_json_options(.{ connection = options }, 0));
    return value, error;
}

// The document as a `Json_Value` tree, which the caller releases with `free_json` (from
// Extensions/Json); any JSON can be read this way, whatever `T` a column would map it to.
//
// - raw: the document.
// - options: decoding options for this call.
json_value :: (raw: Json_Raw, options := Json_Options.{}) -> Json_Module.Json_Value, Json_Module.Json_Error {
    value, error := Json_Module.from_json(Json_Module.Json_Value, raw.text, module_json_options(.{ connection = options }, 0));
    return value, error;
}

// `uuid`: the 16 bytes in network order.
Sql_Uuid :: struct {
    bytes: [16] u8;
}

// `timestamptz`: an instant, in microseconds since 2000-01-01 00:00:00 UTC (Postgres' own epoch).
// TIMESTAMP_INFINITY and TIMESTAMP_MINUS_INFINITY are `infinity` and `-infinity`.
Timestamp :: struct {
    microseconds: s64;
}

// `timestamp` (without time zone): a wall-clock reading, in microseconds since 2000-01-01 00:00:00.
Local_Timestamp :: struct {
    microseconds: s64;
}

// `date`: days since 2000-01-01. DATE_INFINITY and DATE_MINUS_INFINITY are `infinity` and
// `-infinity`.
Sql_Date :: struct {
    days: s32;
}

// `time` (without time zone): microseconds since midnight.
Sql_Time :: struct {
    microseconds: s64;
}

// `interval`: months, days and microseconds are kept apart, as Postgres keeps them, because a
// month has no fixed number of days and a day has no fixed number of microseconds across a
// daylight-saving change. From PostgreSQL 17 `infinity` is every field at S32_MAX / S64_MAX and
// `-infinity` every field at the minimum.
Sql_Interval :: struct {
    months: s32;
    days: s32;
    microseconds: s64;
}

// `numeric`: an exact decimal, as its text: "-12.3400", "0", "NaN", "Infinity", "-Infinity".
// `numeric_to_s64` and `numeric_to_float64` convert it.
Numeric :: struct {
    text: string;
}

// `infinity` of a `Timestamp` or `Local_Timestamp`, as the server stores it.
TIMESTAMP_INFINITY :: S64_MAX;
// `-infinity` of a `Timestamp` or `Local_Timestamp`.
TIMESTAMP_MINUS_INFINITY :: S64_MIN;
// `infinity` of a `Sql_Date`.
DATE_INFINITY :: S32_MAX;
// `-infinity` of a `Sql_Date`.
DATE_MINUS_INFINITY :: S32_MIN;

// The number of microseconds in a day.
MICROSECONDS_PER_DAY :: 86_400_000_000;

// - microseconds: microseconds since 1970-01-01 00:00:00 UTC.
timestamp_from_unix_microseconds :: (microseconds: s64) -> Timestamp {
    return .{ microseconds - UNIX_TO_POSTGRES_MICROSECONDS };
}

// Microseconds since 1970-01-01 00:00:00 UTC.
//
// - t: the instant.
unix_microseconds :: (t: Timestamp) -> s64 {
    return t.microseconds + UNIX_TO_POSTGRES_MICROSECONDS;
}

// The current time from the system clock.
now :: () -> Timestamp {
    return timestamp_from_unix_microseconds(to_microseconds(current_time_consensus() - APOLLO_TIME_FOR_JAN_1_1970));
}

// The date of a proleptic Gregorian calendar day. Year 0 is 1 BC, as in ISO 8601. A month or day
// past its range rolls over into the next larger part (month 13 is January of the next year, day 0
// the last day of the month before), and a day too far for a `Sql_Date` is DATE_INFINITY or
// DATE_MINUS_INFINITY.
//
// - year: the year; 0 is 1 BC.
// - month: 1 to 12.
// - day: the day of the month, from 1.
date_from_civil :: (year: s64, month: s64, day: s64) -> Sql_Date {
    days, _, beyond := civil_instant(year, month, day, 0, 0, 0, 0);

    if beyond > 0 || days >= DATE_INFINITY return .{ DATE_INFINITY };
    if beyond < 0 || days <= DATE_MINUS_INFINITY return .{ DATE_MINUS_INFINITY };

    return .{ cast(s32) days };
}

// The year, month and day of a date.
//
// - date: the date, which must not be infinite.
civil_from_date :: (date: Sql_Date) -> year: s64, month: s64, day: s64 {
    year, month, day := civil_from_days(cast(s64) date.days + DAYS_1970_TO_2000);
    return year, month, day;
}

// The instant at that wall-clock reading, taken as UTC. A part past its range rolls over into the
// next larger one, and an instant too far for a `Timestamp` is TIMESTAMP_INFINITY or
// TIMESTAMP_MINUS_INFINITY.
//
// - year: the year; 0 is 1 BC.
// - month: 1 to 12.
// - day: the day of the month, from 1.
// - hour: 0 to 23.
// - minute: 0 to 59.
// - second: 0 to 59.
// - microsecond: 0 to 999999.
timestamp_from_civil :: (year: s64, month: s64, day: s64, hour := 0, minute := 0, second := 0, microsecond := 0) -> Timestamp {
    days, of_day, beyond := civil_instant(year, month, day, hour, minute, second, microsecond);

    // The finite instants lie strictly between the two infinities.
    last_day := (TIMESTAMP_INFINITY - 1) / MICROSECONDS_PER_DAY;
    first_day := TIMESTAMP_MINUS_INFINITY / MICROSECONDS_PER_DAY;

    if beyond > 0 || days > last_day || (days == last_day && of_day > (TIMESTAMP_INFINITY - 1) - last_day * MICROSECONDS_PER_DAY) {
        return .{ TIMESTAMP_INFINITY };
    }

    // first_day * MICROSECONDS_PER_DAY is above S64_MIN, as S64_MIN is no whole number of days, so
    // part of the day before it is still finite.
    if beyond < 0 || days < first_day - 1 return .{ TIMESTAMP_MINUS_INFINITY };

    if days == first_day - 1 {
        before := of_day - MICROSECONDS_PER_DAY;

        if before <= TIMESTAMP_MINUS_INFINITY - first_day * MICROSECONDS_PER_DAY return .{ TIMESTAMP_MINUS_INFINITY };

        return .{ first_day * MICROSECONDS_PER_DAY + before };
    }

    return .{ days * MICROSECONDS_PER_DAY + of_day };
}

// Spans of time as an `Sql_Interval`, for arithmetic on timestamps: `Pg.now() - Pg.days(7)`. A day is
// a calendar day, not 24 hours, as in Postgres; the rest are exact.
//
// - count: how many calendar days; negative for the past.
days :: (count: s32) -> Sql_Interval {
    return .{ days = count };
}

// An interval of exact hours.
//
// - count: how many hours; negative for the past.
hours :: (count: s64) -> Sql_Interval {
    return .{ microseconds = count * MICROSECONDS_PER_HOUR };
}

// An interval of exact minutes.
//
// - count: how many minutes; negative for the past.
minutes :: (count: s64) -> Sql_Interval {
    return .{ microseconds = count * MICROSECONDS_PER_MINUTE };
}

// An interval of exact seconds.
//
// - count: how many seconds; negative for the past.
seconds :: (count: s64) -> Sql_Interval {
    return .{ microseconds = count * MICROSECONDS_PER_SECOND };
}

// Every field negated.
//
// - interval: the interval to negate.
operator - :: (interval: Sql_Interval) -> Sql_Interval {
    return .{ -interval.months, -interval.days, -interval.microseconds };
}

// Months, days and microseconds added field by field.
//
// - a: the first interval.
// - b: the second interval.
operator + :: (a: Sql_Interval, b: Sql_Interval) -> Sql_Interval {
    return .{ a.months + b.months, a.days + b.days, a.microseconds + b.microseconds };
}

// Months, days and microseconds subtracted field by field.
//
// - a: the interval to take from.
// - b: the interval to take away.
operator - :: (a: Sql_Interval, b: Sql_Interval) -> Sql_Interval {
    return .{ a.months - b.months, a.days - b.days, a.microseconds - b.microseconds };
}

// The months come first, clamping the day to the end of the month ("Jan 31 + 1 month" is the end of
// February), then the days and the rest, all on the UTC calendar. An infinite timestamp stays as it is.
//
// - t: the instant.
// - interval: the span to add.
operator + :: (t: Timestamp, interval: Sql_Interval) -> Timestamp {
    if t.microseconds == TIMESTAMP_INFINITY || t.microseconds == TIMESTAMP_MINUS_INFINITY return t;

    microseconds := t.microseconds;

    if interval.months != 0 {
        whole_days := floor_divide(microseconds, MICROSECONDS_PER_DAY);
        time_of_day := microseconds - whole_days * MICROSECONDS_PER_DAY;
        year, month, day := civil_from_date(.{ cast(s32) whole_days });
        index := year * MONTHS_PER_YEAR + (month - 1) + interval.months;

        year = floor_divide(index, MONTHS_PER_YEAR);
        month = index - year * MONTHS_PER_YEAR + 1;
        day = min(day, days_in_month(year, month));
        microseconds = cast(s64) date_from_civil(year, month, day).days * MICROSECONDS_PER_DAY + time_of_day;
    }

    return .{ microseconds + interval.days * MICROSECONDS_PER_DAY + interval.microseconds };
}

// `t + interval`.
//
// - interval: the span to add.
// - t: the instant.
operator + :: (interval: Sql_Interval, t: Timestamp) -> Timestamp {
    return t + interval;
}

// `t` plus the negated interval.
//
// - t: the instant.
// - interval: the span to take away.
operator - :: (t: Timestamp, interval: Sql_Interval) -> Timestamp {
    return t + (-interval);
}

// `Sql_Uuid` from "0f8fad5b-d9cb-469f-a165-70867728950e" (dashes optional, any case).
//
// - text: the uuid in hex, with or without dashes.
parse_uuid :: (text: string) -> Sql_Uuid, bool {
    u: Sql_Uuid;
    count := 0;
    i := 0;

    while i < text.count {
        if text[i] == #char "-" {
            i += 1;
            continue;
        }

        if count == 16 || i + 1 >= text.count return .{}, false;

        high := hex_value(text[i]);
        low := hex_value(text[i + 1]);

        if high < 0 || low < 0 return .{}, false;

        u.bytes[count] = cast(u8) (high * 16 + low);
        count += 1;
        i += 2;
    }

    return u, count == 16;
}

// "0f8fad5b-d9cb-469f-a165-70867728950e", in temporary storage.
//
// - u: the uuid.
uuid_text :: (u: Sql_Uuid) -> string {
    DIGITS :: "0123456789abcdef";
    out := talloc_string(36);
    at := 0;

    DASH_BEFORE :: s64.[4, 6, 8, 10]; // 8-4-4-4-12 hex digits

    for u.bytes {
        if array_find(DASH_BEFORE, it_index) {
            out[at] = #char "-";
            at += 1;
        }

        out[at] = DIGITS[it >> 4];
        out[at + 1] = DIGITS[it & 0xf];
        at += 2;
    }

    return out;
}

// The integer part of a numeric; false for NaN, the infinities, or one out of range. A fraction
// is truncated toward zero.
//
// - n: the numeric.
numeric_to_s64 :: (n: Numeric) -> s64, bool {
    text := n.text;
    dot := find_index_from_left(text, #char ".");

    if dot >= 0 text.count = dot;
    if text == "-" || text == "-0" return 0, true;

    value, valid, rest := string_to_int(text, 10, s64);

    return value, valid && !rest;
}

// The numeric as a float, and false if its text does not read as a number.
//
// - n: the numeric.
numeric_to_float64 :: (n: Numeric) -> float64, bool {
    if n.text == "NaN" return FLOAT64_NAN, true;
    if n.text == "Infinity" return FLOAT64_INFINITY, true;
    if n.text == "-Infinity" return -FLOAT64_INFINITY, true;

    value, valid, rest := string_to_float64(n.text);

    return value, valid && !rest;
}

#scope_module

DAYS_1970_TO_2000 :: 10_957;

// The Gregorian calendar repeats every 400 years (an era) of 146,097 days. Counting years from
// March 1 puts the leap day last, so months 0..11 (March..February) have the lengths
// 31 30 31 30 31 31 30 31 30 31 31 28/29, and month m starts on day (153m + 2) / 5 of that year.
YEARS_PER_ERA :: 400;
YEARS_PER_CENTURY :: 100;
YEARS_PER_LEAP_DAY :: 4;
DAYS_PER_ERA :: 146_097;
DAYS_PER_YEAR :: 365;
DAYS_PER_4_YEARS :: 4 * DAYS_PER_YEAR + 1;
DAYS_PER_CENTURY :: 100 * DAYS_PER_YEAR + 24;
MONTHS_PER_YEAR :: 12;
MARCH :: 3;
MONTH_START_SCALE :: 153; // with MONTH_START_DIVISOR: the start of month m is (153m + 2) / 5
MONTH_START_DIVISOR :: 5;
DAYS_0000_03_01_TO_1970 :: 719_468; // from the March 1 that starts era 0 to 1970-01-01

// Days since 1970-01-01 of a proleptic Gregorian date (valid for any year).
days_from_civil :: (year: s64, month: s64, day: s64) -> s64 {
    y := ifx month < MARCH then year - 1 else year;
    era := floor_divide(y, YEARS_PER_ERA);
    year_of_era := y - era * YEARS_PER_ERA;
    shifted_month := (month + MONTHS_PER_YEAR - MARCH) % MONTHS_PER_YEAR;
    day_of_year := (MONTH_START_SCALE * shifted_month + 2) / MONTH_START_DIVISOR + day - 1;
    day_of_era := year_of_era * DAYS_PER_YEAR + year_of_era / 4 - year_of_era / 100 + day_of_year;

    return era * DAYS_PER_ERA + day_of_era - DAYS_0000_03_01_TO_1970;
}

civil_from_days :: (days: s64) -> year: s64, month: s64, day: s64 {
    z := days + DAYS_0000_03_01_TO_1970;
    era := floor_divide(z, DAYS_PER_ERA);
    day_of_era := z - era * DAYS_PER_ERA;
    // Leap days pushed back out, so that dividing by 365 gives the year of the era.
    year_of_era := (day_of_era - day_of_era / (DAYS_PER_4_YEARS - 1) + day_of_era / DAYS_PER_CENTURY - day_of_era / (DAYS_PER_ERA - 1)) / DAYS_PER_YEAR;
    day_of_year := day_of_era - (DAYS_PER_YEAR * year_of_era + year_of_era / 4 - year_of_era / 100);
    shifted_month := (MONTH_START_DIVISOR * day_of_year + 2) / MONTH_START_SCALE;
    day := day_of_year - (MONTH_START_SCALE * shifted_month + 2) / MONTH_START_DIVISOR + 1;
    month := (shifted_month + MARCH - 1) % MONTHS_PER_YEAR + 1;
    year := year_of_era + era * YEARS_PER_ERA;

    if month < MARCH year += 1;

    return year, month, day;
}

// Days since 2000-01-01 and the microseconds into that day of a civil date and time whose parts
// may each be past their ranges, or `beyond` 1 or -1 when the instant is so far that the sums
// could overflow. Every part is split into whole 400-year eras and a small rest, so the sums
// below stay exact.
civil_instant :: (year: s64, month: s64, day: s64, hour: s64, minute: s64, second: s64, microsecond: s64) -> days: s64, microsecond_of_day: s64, beyond: s64 {
    // An estimate in days first. Its error is under a million days, so past 2^40 days it tells
    // the side, and short of that no part below is big enough to overflow.
    FAR_DAYS :: cast(float64) (1 << 40);
    estimate := cast(float64) year * (cast(float64) DAYS_PER_ERA / YEARS_PER_ERA)
        + cast(float64) month * (cast(float64) DAYS_PER_ERA / (YEARS_PER_ERA * MONTHS_PER_YEAR))
        + cast(float64) day + cast(float64) hour / 24 + cast(float64) minute / (24 * 60)
        + cast(float64) second / (24 * 60 * 60) + cast(float64) microsecond / MICROSECONDS_PER_DAY;

    if estimate > FAR_DAYS return 0, 0, 1;
    if estimate < -FAR_DAYS return 0, 0, -1;

    // The time of day: whole days, and the microseconds left over.
    extra_days := floor_divide(hour, 24) + floor_divide(minute, 24 * 60) + floor_divide(second, 24 * 60 * 60) + floor_divide(microsecond, MICROSECONDS_PER_DAY);
    of_day := floor_modulo(hour, 24) * MICROSECONDS_PER_HOUR + floor_modulo(minute, 24 * 60) * MICROSECONDS_PER_MINUTE
        + floor_modulo(second, 24 * 60 * 60) * MICROSECONDS_PER_SECOND + floor_modulo(microsecond, MICROSECONDS_PER_DAY);

    extra_days += floor_divide(of_day, MICROSECONDS_PER_DAY);
    of_day = floor_modulo(of_day, MICROSECONDS_PER_DAY);

    // The date: months into years, then years and days into eras.
    month_years := floor_divide(month - 1, MONTHS_PER_YEAR);
    month_of_year := floor_modulo(month - 1, MONTHS_PER_YEAR) + 1;
    days_left := day - 1;
    eras := floor_divide(year, YEARS_PER_ERA) + floor_divide(month_years, YEARS_PER_ERA)
        + floor_divide(days_left, DAYS_PER_ERA) + floor_divide(extra_days, DAYS_PER_ERA);
    year_of_era := floor_modulo(year, YEARS_PER_ERA) + floor_modulo(month_years, YEARS_PER_ERA);
    day_of_era := floor_modulo(days_left, DAYS_PER_ERA) + floor_modulo(extra_days, DAYS_PER_ERA);

    days := eras * DAYS_PER_ERA + days_from_civil(year_of_era, month_of_year, 1 + day_of_era) - DAYS_1970_TO_2000;

    return days, of_day, 0;
}

floor_modulo :: (a: s64, b: s64) -> s64 {
    return a - floor_divide(a, b) * b;
}

floor_divide :: (a: s64, b: s64) -> s64 {
    q := a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) q -= 1;
    return q;
}

DAYS_IN_MONTH :: s64.[31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

days_in_month :: (year: s64, month: s64) -> s64 {
    leap := year % YEARS_PER_LEAP_DAY == 0 && (year % YEARS_PER_CENTURY != 0 || year % YEARS_PER_ERA == 0);

    return DAYS_IN_MONTH[month - 1] + ifx month == 2 && leap then 1 else 0;
}

hex_value :: (c: u8) -> s64 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
    if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;
    return -1;
}

#scope_module

MICROSECONDS_PER_HOUR :: 60 * MICROSECONDS_PER_MINUTE;

MICROSECONDS_PER_MINUTE :: 60 * MICROSECONDS_PER_SECOND;

MICROSECONDS_PER_SECOND :: 1_000_000;

// Microseconds from 1970-01-01 (the Unix epoch) to 2000-01-01.
UNIX_TO_POSTGRES_MICROSECONDS :: 946_684_800_000_000;
