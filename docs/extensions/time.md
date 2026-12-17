# Time

`#import "Extensions/Time"` provides civil dates, exact instants, explicit time zones and calendar-aware spans. Calendar differences, balancing, rounding and totals use the same ordered arithmetic as addition, including variable-length zoned days.

Names follow jiff 1.0 where Jai allows. `Zoned_Date_Time` is jiff's `ZonedDateTime` (called `Zoned` before 1.0), and `to_zoned_date_time` is `Timestamp::to_zoned_datetime`. Jai conventions replace Rust's. Types are `Snake_Case`, and methods are free procedures that take the value first, so `until(a, b)` is `a.until(b)`.

## Compared with other libraries

[rluba/jai-date](https://github.com/rluba/jai-date) is one small file of civil dates: a `Date` of year, month and day, with add, compare, ISO and German text, and a leap-year test. It needs the `uniform` regex module for parsing.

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

Time is a full time library. jai-date is a date adder. The differences that matter are explicit zones with DST handling, exact instants, spans, and parse errors that say where. jai-date's only extra is German dates, which a pattern covers (`%d.%m.%Y`).

## Types

| Type | Holds |
| --- | --- |
| `Timestamp` | An instant, independent of any zone. |
| `Date`, `Time_Of_Day`, `Date_Time` | A civil date and wall-clock reading. They do not identify an instant. |
| `Time_Zone` | A mapping from an instant to an offset east of UTC. |
| `Zoned_Date_Time` | An instant with its zone and resolved offset. |
| `Span` | Ten calendar and clock units with one shared sign. |
| `Signed_Duration` | Exact elapsed seconds and nanoseconds. |

`Date`, `Time_Of_Day` and `Date_Time` use the proleptic Gregorian calendar. ISO weeks start on Monday, and week one contains January 4. Years include zero and run from -9999 through 9999.

### Time zones

A zone is UTC, a fixed offset, or immutable TZif/POSIX rules. No conversion implicitly uses the machine's zone. `time_zone_system` opts in to it.

Converting civil time back to an instant can hit a gap or a fold. Four modes choose the result:

- `COMPATIBLE` resolves a gap later and a fold earlier.
- `EARLIER`, `LATER` and `REJECT` make the other choices explicit.

### Zoned arithmetic

Adding calendar units to a `Zoned_Date_Time` first changes its civil reading and resolves it again. Clock units then advance the exact timeline. So one day keeps the wall-clock time across a DST change, while 24 hours advances exactly 24 hours.

### Spans

Years, months and weeks need a relative date or zoned value to acquire an elapsed length. Zoned days also vary in length. Span conversions that involve calendar units use overloads taking `relative: Date` or `relative: Zoned_Date_Time`. Clock-only conversions need neither.

Without a relative value, days balance as 24 hours. Months, years and weeks require a relative value. `Timestamp` span arithmetic rejects every calendar unit, including days.

### Periods and day ranges

- Period helpers on `Date` (`first_of_month`, `last_of_month`, `first_of_year`, `last_of_year`) return days, so an end is the last day, inclusive.
- `Zoned_Date_Time` day ranges (`start_of_day`, `hours_in_day`) are half-open and end at the next day's start.
- To get the local date of an instant, use `to_civil(zone, instant).date`. The zone decides which year a late-evening instant belongs to.

## Errors and ordering

Fallible procedures return a value and a `Time_Error`. `.NONE` means success. An error has a static message and a zero-based byte offset for text and binary parsing, otherwise -1. Errors never need freeing. Do not use a failed result.

`compare` returns -1, 0 or 1. `equal` and `hash` use the same semantic fields.

- `Zoned_Date_Time` comparison and hashing depend only on the instant.
- Span ordering requires `span_compare` and an appropriate relative value.
- Zone ordering compares kind and rule content, never pointer addresses.

## Ownership of zones

Civil, instant, duration and span calculations allocate nothing. Formatting appends to a caller's `String_Builder`.

Zone rules copy their input and share immutable storage with an atomic reference count. Jai assignment has no retain or release hook, so ownership is explicit:

- A successful zone loader returns one owned reference.
- `time_zone_retain(zone)` acquires another.
- `time_zone_free(*zone)` releases an owner and resets it to UTC.
- Ordinary assignment borrows a handle.
- `Zoned_Date_Time`, transition cursors and abbreviation slices borrow their zone. An owner must outlive them.
- UTC and fixed zones own no storage.

ISO parsing of an owning `Time_Zone` or `Zoned_Date_Time` returns one owned zone reference, released through the zone field. An unnamed ruleset has no lossless ISO zone identifier, so formatting it returns `UNSUPPORTED` instead of replacing its rules with a fixed offset.

The module keeps a synchronized cache of named zones, up to 64. Eviction releases the cache's reference. A cached name is found by comparing the stored path with the requested directory and name. A hit allocates nothing and reads only `TZDIR`.

Public handles are checked against a registry before use, so an invalid public literal never dereferences an arbitrary pointer. Recently validated handles are found without taking the registry lock. Releasing the last owner clears them first.

## Parsing and formatting

`parse(Type, text)` reads ISO dates, clock readings, date-times, RFC 3339 timestamps, offsets, RFC 9557 zoned values and ISO duration spans.

- A fraction keeps nine digits; any digits after them are read and dropped.
- A timestamp may have a leap second, `23:59:60` in UTC, written in any offset. It is read as the second before it (`23:59:59`), and a `:60` anywhere else is an error. There is no table of the leap seconds that happened, so one on any other day of the year is accepted. `Time_Of_Day` and the other types reject a second of 60.
- Offsets are `+hh:mm` with `hh` up to 23, or `Z`.
- Lowercase `t` and `z`, and a space as the date-time separator, are accepted.
- `Zoned_Date_Time` input rejects a conflicting numeric offset and zone. It also accepts a bare zone annotation.

`format(*builder, value)` emits canonical text. It uses `T`, a UTC `Z` for timestamps, and trimmed fractional zeros. Signed durations use seconds-only ISO duration text. Zones use bracketed names or fixed offsets.

### Patterns

Pattern formatting and parsing use English names. No locale state is consulted. The directives are:

```
%Y %m %d %e %H %I %M %S %f %.f %p %j %a %A %b %B %z %:z %Z %Q %V %G %u %s %%
```

`-` and `_` are padding flags.

- `%Q` is the IANA name.
- `%Z` abbreviations need an explicit zone unless it is UTC or GMT.
- `%s` is Unix seconds.
- `%f` has nine digits. `%.f` is an optional, trimmed fraction including its dot.
- Missing required fields and conflicting fields are errors.

## Json and Basic interop

Json uses the `time_json_encode` and `time_json_decode` field-handler pair. Alias it inside a containing struct with `@json(with=time_json)`, as in [Json's custom field handlers](json.md).

- Civil values, instants, spans and fixed or UTC zones work in both directions.
- Rule zones, and zoned values with rules, encode normally. Their custom Json decoder rejects them, because Json has no cleanup hook for an owning handler when a later field fails. Decode those ISO strings with `parse` and release the returned zone explicitly.

Basic interop uses the qualified `Basic.Apollo_Time` and `Basic.Calendar_Time`.

- Apollo conversions reject subnanosecond precision.
- Conversion to `Calendar_Time` rejects submillisecond precision rather than losing it silently.
- Calendar interop translates the zero-based month and day fields. A civil value carries no implicit local zone.

## Limits and zone lookup

`Time_Options` bounds text bytes, TZif bytes, transitions, local-time types and abbreviation bytes before allocation. Every text and TZif parser takes it. Negative limits are errors. File counts never cause unbounded allocation.

Named-zone lookup uses the first of these that applies:

1. The explicit `directory` argument, when supplied.
2. `TZDIR`.
3. `/usr/share/zoneinfo` on Unix.

Names must not escape that directory. Windows requires an explicit directory or `TZDIR`.

System-zone lookup uses `TZ` (a POSIX string, `:name` or an IANA name), then `/etc/localtime` on Unix. Windows without `TZ` is unsupported.

TZif versions 1 to 4 and their POSIX footers are supported. Leap seconds are rejected.

The module imports `Basic`, `String`, `File`, `Hash_Table`, `Atomics`, `Extensions/System` and `Extensions/Json`. `timestamp_now` reuses `Basic.current_time_consensus()`. No embedded tz database or external service is required.

## Representation and range

Civil fields use compact widths. Calculations widen to `s64` before narrowing. Span calendar fields are `s32` and clock fields are `s64`. Even the clock fields cannot safely be multiplied into one nanosecond counter.

Operations check range before narrowing. They decompose signed seconds and nanoseconds by quotient and remainder. Exact clock sums use Basic `S128` intermediates before the checked narrowing. `span_check` excludes each field's signed minimum, so negation is total.

Timestamp and duration nanoseconds have magnitude below one billion and the sign of the seconds when the seconds are nonzero. With zero seconds, either sign is valid. Unix -0.001 seconds is `{seconds = 0, nanoseconds = -1000000}`.

Timestamps cover -9999-01-02T01:59:59Z through 9999-12-30T22:00:00Z, inclusive. Every valid offset therefore maps into the civil range. Conversions from civil values outside that instant range return `OUT_OF_RANGE`.

Public fields are transparent. Constructors and parsers validate, and other procedures assume valid values. Invalid literals have unspecified results but never allow out-of-bounds access, crashes or unbounded work.

## Testing and benchmarks

```sh
jacket test --path stdlib/Extensions/Time
jacket test --path stdlib/Extensions/Time --interp
jailint -D warnings stdlib/Extensions/Time/module.jai
jaifmt --check stdlib/Extensions/Time/*.jai
jacket doc stdlib/Extensions/Time --check
jacket bench --path stdlib/Extensions/Time
```

The tests read generated conformance fixtures, not the system zone files (`/usr/share/zoneinfo`, `TZDIR`), so they behave the same on every machine. `jacket test` builds the fixtures before the run when `target/time-conformance` is missing. Offline, or without Python 3, the run stops with the command to run by hand. A test run any other way fails with that command in its message.

Generate the fixtures with:

```sh
PYTHONPATH=tools python3 tools/portable/build_portable.py data
```

`tests/text-conformance.jai` checks `parse` and `format` of dates, date-times and times against the lists of valid and invalid strings in the JSON Schema Test Suite and the examples of RFC 3339 section 5.8. `tools/time_conformance/text_suite.py` pins them and works out the instant and canonical text of each valid date-time from the calendar. The few cases that only a table of published leap seconds could decide are left out.

`tools/time_conformance/fetch.py` pins a tzdata wheel, unpacks its TZif files and writes offsets, abbreviations and gap/fold vectors using Python `zoneinfo`. `JACKET_OUTPUT_DIR` relocates these fixtures along with other repository output.

Benchmarks are in `benches/bench.jai`. They measure civil add and until, zone conversion, RFC 3339 text, cached lookup, and offset lookup with table and POSIX rules. Python's `datetime` uses microseconds, so its parse and format comparison does less precision work.

## Credits

The API follows [jiff](https://github.com/BurntSushi/jiff) by Andrew Gallant and its contributors (Unlicense OR MIT). The license texts are `LICENSE-jiff-MIT` and `LICENSE-jiff-UNLICENSE` in `stdlib/Extensions/Time/`. A few tests adapt examples from jiff's documentation. See [Third-party material](../third-party.md) for every credit in the repository.

## Changing it

`module.jai` only loads the module's files. Public contracts and examples sit beside their code. Each file starts with its public procedures and keeps private helpers after `#scope_module`.

| File | Holds |
| --- | --- |
| `types.jai` | value, error and option types |
| `numeric.jai` | checked integer and 128-bit arithmetic |
| `civil.jai` | dates, clock readings, civil arithmetic |
| `instants.jai` | timestamps, durations, offsets |
| `spans.jai` | `until`/`since`, rounding, balancing, totals |
| `zone_load.jai` | TZif and POSIX loading, the zone cache, the handle registry |
| `zoned_date_time.jai` | offset lookup, civil-to-instant resolution, transitions |
| `ordering.jai` | `compare`, `equal`, `hash` |
| `text.jai` | ISO `parse` and `format` |
| `pattern.jai` | pattern `format` and `parse_format` |
| `interop.jai` | `Basic` time values and Json |

- Calendar differences start from an estimate taken from the calendar fields, then widen and bisect from it. A difference costs a few additions rather than a search over each unit.
- Civil-to-instant resolution only considers offsets in effect within 26 hours of the reading.
- Before implementing a phase, write its regression tests under this module.
- Add bounded TZif conformance data through the portable data-fixture workflow, not host zone files.
- Validate native and interpreter behavior, allocation balance and malformed-input offsets.
