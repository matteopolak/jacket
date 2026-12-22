# Time

`Extensions/Time` keeps apart three things that are easy to confuse: an instant on the timeline (`Timestamp`), a reading of a calendar and clock (`Date`, `Time_Of_Day`, `Date_Time`), and a reading in a particular place (`Zoned_Date_Time`, an instant with its zone and offset). Nothing turns one into another without being told the zone, and nothing uses the machine's zone unless you ask with `time_zone_system`. The names follow jiff 1.0 where Jai allows, with `Snake_Case` types and free procedures that take the value first, so jiff's `a.until(b)` is `until(a, b)`.

## Dates and spans

A `Span` holds years, months, weeks, days and clock units with one shared sign. Adding one to a date is ordinary calendar arithmetic, so a month from 31 January is the last day of February, unless you pass `.REJECT`, and `until` gives the difference in whatever units you ask for:

```jai
#import "Basic";
#import "Extensions/Time";

main :: () {
    start, _ := date(2024, 1, 31);
    renewal, _ := add(start, Span.{ months = 1 });
    print("% %\n", iso(renewal), weekday(renewal));

    _, error := add(start, Span.{ months = 1 }, .REJECT);
    print("% %\n", error.kind, error.message);

    due, _ := date(2024, 12, 25);
    span, _ := until(start, due, largest = .MONTH);
    print("% months % days\n", span.months, span.days);
    days, _ := until(start, due);
    print("% days\n", days.days);
}

iso :: (value: $T) -> string {
    builder: String_Builder;
    format(*builder, value);
    return builder_to_string(*builder,, temp);
}
```

```text
2024-02-29 THURSDAY
INVALID_VALUE day absent in target month
10 months 25 days
329 days
```

Every procedure that can fail returns its value and a `Time_Error`, where `.NONE` means success and the value of a failed call mustn't be used. An error has a static message, and for a syntax error in text or binary input a zero-based byte `offset`; there's nothing to free. `compare` returns -1, 0 or 1, and `equal` and `hash` use the same fields. A `Zoned_Date_Time` compares and hashes by its instant alone, spans are compared with `span_compare` (with a date to measure against when calendar units are involved), and zones compare by their rules, never by address.

Dates are proleptic Gregorian, from year -9999 to 9999, zero included. ISO weeks start on Monday and week 1 is the one holding 4 January. `weekday`, `day_of_year`, `iso_week`, `nth_weekday_of_month`, `days_in_month` and `is_leap_year` answer the usual questions, and `first_of_month`, `last_of_month`, `first_of_year` and `last_of_year` return days, so the end is the last day, inclusive.

Years, months and weeks have no fixed length, and on a zoned timeline neither does a day. The conversions that need a length (`span_balance`, `span_round`, `span_total`, `span_to_duration`, `span_compare`) take `relative:` a `Date` or a `Zoned_Date_Time`. Without one, days count as 24 hours and the larger units are refused, and `Timestamp` arithmetic rejects every calendar unit, days included.

## Zones

A zone is UTC, a fixed offset, or a set of rules from a TZif file or a POSIX string such as `EST5EDT,M3.2.0,M11.1.0`. Local times that fall in a spring-forward gap or an autumn fold need a choice, and `Disambiguation` makes it: `.COMPATIBLE`, the default, goes later for a gap and earlier for a fold, and there are `.EARLIER`, `.LATER` and `.REJECT`. Adding calendar units to a `Zoned_Date_Time` changes its local reading and resolves it again, while clock units move along the real timeline, so a day keeps the time on the wall across a change of offset and 24 hours doesn't:

```jai
#import "Basic";
#import "Extensions/Time";

main :: () {
    zone, error := time_zone_from_posix("EST5EDT,M3.2.0,M11.1.0");
    assert(error.kind == .NONE);
    defer time_zone_free(*zone);

    // 02:30 on 10 March doesn't exist here.
    wall := Date_Time.{ .{ 2024, 3, 10 }, .{ 2, 30, 0, 0 } };
    moved, _ := to_zoned_date_time(wall, zone);
    show(moved);
    _, rejected := to_zoned_date_time(wall, zone, .REJECT);
    print("%\n", rejected.kind);

    saturday, _ := to_zoned_date_time(Date_Time.{ .{ 2024, 3, 9 }, .{ 12, 0, 0, 0 } }, zone);
    tomorrow, _ := add(saturday, Span.{ days = 1 });
    later, _ := add(saturday, Span.{ hours = 24 });
    show(saturday);
    show(tomorrow);
    show(later);

    hours, _ := hours_in_day(tomorrow);
    print("%\n", hours);
    apart, _ := until(saturday, tomorrow, largest = .HOUR);
    print("% hours\n", apart.hours);
}

show :: (value: Zoned_Date_Time) {
    builder: String_Builder;
    format(*builder, value, "%Y-%m-%d %H:%M %:z");
    print("%\n", builder_to_string(*builder,, temp));
}
```

```text
2024-03-10 03:30 -04:00
GAP
2024-03-09 12:00 -05:00
2024-03-10 12:00 -04:00
2024-03-10 13:00 -04:00
23
23 hours
```

`time_zone_get("Europe/Amsterdam")` loads a named zone from the folder you pass as `directory`, else from `TZDIR`, else from `/usr/share/zoneinfo` on Unix, and Windows needs one of the first two. Names can't escape that folder, TZif versions 1 to 4 and their POSIX footers are read, and files with leap seconds are refused. No time zone database is built in. `time_zone_system` reads `TZ` (a POSIX string, `:name` or an IANA name), then `/etc/localtime` on Unix, and on Windows without `TZ` it isn't supported. `to_civil(zone, instant).date` gives the local date of an instant, which near midnight depends on the zone.

### Who frees a zone

Loading rules allocates, and copies of a `Time_Zone` share the rules through a reference count, which Jai can't manage for you:

- A successful loader hands you one reference.
- `time_zone_free(*zone)` releases it and resets the variable to UTC.
- Plain assignment borrows, and `time_zone_retain(zone)` takes a reference of your own.
- A `Zoned_Date_Time`, a transition cursor and an abbreviation slice all borrow the zone, so its owner must outlive them.
- UTC and fixed offsets own nothing.

Parsing a `Time_Zone` or `Zoned_Date_Time` also returns one reference, freed through the zone field, and a ruleset with no name can't be written as ISO text, so formatting it is `UNSUPPORTED` rather than quietly turned into a fixed offset. Up to 64 named zones are kept in a shared cache, where a hit allocates nothing, and every public handle is checked against a registry before use, so a made-up one is never dereferenced.

## Text

`parse(Type, text)` reads ISO dates, clock readings, date-times, RFC 3339 timestamps, offsets, RFC 9557 zoned values and ISO durations, and `format(*builder, value)` writes canonical text into your `String_Builder`, with `T`, a `Z` for UTC timestamps and trailing zeros of a fraction trimmed. `format` also takes a pattern and `parse_format` reads with one:

```jai
#import "Basic";
Time :: #import "Extensions/Time";
using Time;
#import "Extensions/Json";

Meeting :: struct {
    time_json_encode :: Time.time_json_encode;
    time_json_decode :: Time.time_json_decode;

    title: string;
    at: Timestamp; @json(with=time_json)
}

main :: () {
    instant, _ := parse(Timestamp, "2024-03-10T07:30:00+01:00");
    print("%\n", iso(instant));

    day, _ := parse_format(Date, "%d.%m.%Y", "31.01.2024");
    builder: String_Builder;
    format(*builder, day, "%A %e %B %Y, week %V");
    print("%\n", builder_to_string(*builder,, temp));

    _, bad := parse(Date, "2024-02-30");
    print("% % %\n", bad.kind, bad.message, bad.offset);
    span, _ := parse(Span, "P1Y2M3DT4H");
    print("% % % %\n", span.years, span.months, span.days, span.hours);

    text := to_json(Meeting.{ "standup", instant });
    print("%\n", text);
    back, error := from_json(Meeting, text);
    print("% %\n", error.kind, iso(back.at));
}

iso :: (value: $T) -> string {
    builder: String_Builder;
    format(*builder, value);
    return builder_to_string(*builder,, temp);
}
```

```text
2024-03-10T06:30:00Z
Wednesday 31 January 2024, week 05
INVALID_VALUE invalid day 0
1 2 3 4
{"title":"standup","at":"2024-03-10T06:30:00Z"}
NONE 2024-03-10T06:30:00Z
```

The directives are `%Y %m %d %e %H %I %M %S %f %.f %p %j %a %A %b %B %z %:z %Z %Q %V %G %u %s %%`, with `-` and `_` as padding flags. Names are English and no locale is consulted. `%Q` is the IANA name, `%Z` abbreviations need an explicit zone unless they are UTC or GMT, `%s` is Unix seconds, `%f` is nine digits and `%.f` an optional trimmed fraction with its dot. A missing or conflicting field is an error.

A few rules of the parser matter in practice. A fraction keeps nine digits and drops the rest. A timestamp may carry a leap second, `23:59:60` UTC written in any offset, and it reads as `23:59:59`, there being no table of which leap seconds happened; a `:60` anywhere else is an error, and `Time_Of_Day` and the other types reject it. Offsets are `+hh:mm` with `hh` up to 23, or `Z`; lowercase `t` and `z` and a space between date and time are accepted; and zoned input rejects a numeric offset that contradicts its zone.

`Time_Options`, which every parser takes, bounds the text, the TZif bytes, transitions, local-time types and abbreviation bytes before anything is allocated, and a negative limit is an error.

## Json and `Basic`

The `time_json_encode` and `time_json_decode` pair makes a time type a Json field, through Json's [custom field handlers](json.md) as in the program above. Civil values, instants, spans and UTC or fixed zones work both ways. Zones with rules, and zoned values that use them, encode, but the decoder refuses them, because Json has no hook to release an owned zone when a later field fails. Parse those strings with `parse` and free the zone yourself.

Conversions to and from `Basic.Apollo_Time` and `Basic.Calendar_Time` refuse to lose precision: Apollo takes no sub-nanoseconds and `Calendar_Time` no sub-milliseconds. Calendar months and days count from zero there and are translated, and a civil value carries no implied zone.

## Range and representation

`Timestamp` covers -9999-01-02T01:59:59Z to 9999-12-30T22:00:00Z, so that any offset maps into the civil range, and converting a civil value outside it is `OUT_OF_RANGE`. The nanoseconds of a timestamp or duration are below a billion in magnitude and share the sign of the seconds when those aren't zero, so Unix -0.001 s is `{seconds = 0, nanoseconds = -1000000}`. Calendar fields of a span are `s32` and clock fields `s64`, arithmetic widens before narrowing and checks the range, and exact clock sums go through `S128`. Public fields are plain: constructors and parsers validate and the rest assumes valid values, so a hand-made invalid literal gives unspecified results but never an out-of-bounds read, a crash or unbounded work.

The module imports `Basic`, `String`, `File`, `Hash_Table`, `Atomics`, `Extensions/System` and `Extensions/Json`, and `timestamp_now` uses `Basic.current_time_consensus()`.

## Compared with jai-date

[rluba/jai-date](https://github.com/rluba/jai-date) is a small file of civil dates, with a `Date` of year, month and day, adding, comparing, ISO and German text and a leap-year test, and it needs the `uniform` regex module to parse. German dates, which a pattern covers here (`%d.%m.%Y`), are built in there.

| Feature | Time | jai-date |
| --- | --- | --- |
| Value types | `Date`, `Time_Of_Day`, `Date_Time`, `Timestamp`, `Zoned_Date_Time`, `Span`, `Signed_Duration` | `Date` only |
| Instants | `Timestamp`, nanoseconds, -9999 to 9999 | none; `date_from_unix_timestamp` keeps only the day |
| Time zones | UTC, fixed offsets, TZif files, POSIX rules, never implicit (`time_zone_system` opts in to the machine zone) | UTC or the machine's zone, through libc `localtime_r` (POSIX only) |
| DST gap and fold | `COMPATIBLE`, `EARLIER`, `LATER`, `REJECT` | no, no zoned times |
| Add to a date | days, weeks, months, years, with checked range | days, months, years; month end clamps; `int` amount wraps silently into `s16` year |
| Differences | `until`/`since` with largest and smallest unit | no, compare only (`compare` returns a subtraction, not -1/0/1) |
| Spans | ten units, calendar-aware, relative conversions | none |
| Rounding | `Rounding` modes and increments | none |
| Parsing | ISO dates, times, RFC 3339, RFC 9557, ISO durations, patterns | `YYYY-MM-DD` prefix by regex, `DD.MM.YYYY`; trailing text is ignored |
| Formatting | canonical ISO, 20 pattern directives, English names | ISO and German `DD.MM.YYYY` |
| Weeks | ISO week number and year, weekday, nth weekday of month | none |
| Leap years and range | `is_leap_year`, `days_in_month`; years -9999 to 9999, checked | `is_leap_year`; `s16` year, unchecked |
| Errors | `Time_Error` with a message and byte offset | `bool`; invalid dates assert in some paths |
| Json | `time_json` field handler | none |
| Basic interop | `Apollo_Time`, `Calendar_Time` | `to_apollo_time`, current date from `Calendar_Time` |
| Allocation | calculations allocate nothing | parsing builds a compiled regex once; `string_from_date` allocates |
| First and last day of a month or year | `first_of_month`, `last_of_month`, `first_of_year`, `last_of_year` | `end_of` |

## Tests and benchmarks

```sh
jacket test --path stdlib/Extensions/Time
jacket test --path stdlib/Extensions/Time --interp
jailint -D warnings stdlib/Extensions/Time/module.jai
jaifmt --check stdlib/Extensions/Time/*.jai
jacket doc stdlib/Extensions/Time --check
jacket bench --path stdlib/Extensions/Time
```

The tests read generated conformance fixtures and no system zone files, so they behave the same everywhere. `jacket test` builds the fixtures when `target/time-conformance` is missing, and without Python 3 or a network it stops with the command to run by hand:

```sh
python3 tools/portable/build_portable.py data
```

`tools/conformance/time/fetch.py` pins a tzdata wheel and writes offsets, abbreviations and gap and fold vectors with Python's `zoneinfo`, and `JACKET_OUTPUT_DIR` moves these fixtures along with other repository output. `tests/text-conformance.jai` checks the parsing and formatting of dates, times and date-times against the valid and invalid strings of the JSON Schema Test Suite and the examples of RFC 3339 section 5.8, pinned by `tools/conformance/time/text_suite.py`, leaving out the few cases only a table of leap seconds could decide. `benches/bench.jai` measures civil add and until, zone conversion, RFC 3339 text, cached lookup, and offset lookup with table and POSIX rules; Python's `datetime` stops at microseconds, so its parse and format numbers do less work.

## Credits

The API follows [jiff](https://github.com/BurntSushi/jiff) by Andrew Gallant and its contributors (Unlicense OR MIT). The licence texts are `LICENSE-jiff-MIT` and `LICENSE-jiff-UNLICENSE` in `stdlib/Extensions/Time/`, and a few tests adapt examples from jiff's documentation. See [Third-party material](../third-party.md) for every credit in the repository.
