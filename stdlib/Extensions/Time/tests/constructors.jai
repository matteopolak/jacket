// Constructors and small helpers: clock validation, month anchors, nth weekdays, instants from
// sub-second units, span negation and zoned values.
#import "Basic";
#import "Extensions/Testing";
Tc :: #import "Extensions/Time";

time_of_day_checks_every_field :: () {
    clock, e := Tc.time_of_day(23, 59, 59, 999999999);

    expect(e.kind == .NONE && clock.hour == 23 && clock.minute == 59 && clock.second == 59 && clock.nanosecond == 999999999, "last nanosecond");
    clock, e = Tc.time_of_day(0, 0, 0);
    expect(e.kind == .NONE && clock.nanosecond == 0, "midnight");

    bad := s64.[
        -1, 0, 0, 0,
        24, 0, 0, 0,
        0, -1, 0, 0,
        0, 60, 0, 0,
        0, 0, -1, 0,
        0, 0, 60, 0,
        0, 0, 61, 0,
        0, 0, 0, -1,
        0, 0, 0, 1000000000,
    ];

    for 0..8 {
        _, err := Tc.time_of_day(bad[it * 4], bad[it * 4 + 1], bad[it * 4 + 2], bad[it * 4 + 3]);
        expect(err.kind == .INVALID_VALUE, tprint("case % must be rejected", it));
    }
} @test

first_of_month_keeps_year_and_month :: () {
    for month: 1..12 {
        d := Tc.first_of_month(Tc.Date.{ 2024, cast(s8) month, cast(s8) Tc.month_length(2024, month) });
        expect(d.year == 2024 && d.month == month && d.day == 1, tprint("month %", month));
    }

    d := Tc.first_of_month(Tc.Date.{ -9999, 1, 1 });

    expect(d.year == -9999 && d.day == 1, "minimum year");
} @test

nth_weekday_finds_each_occurrence :: () {
    // March 2024 starts on a Friday and has 31 days: five Fridays (1, 8, 15, 22, 29), Saturdays and Sundays.
    for n: 1..5 {
        d, e := Tc.nth_weekday_of_month(2024, 3, .FRIDAY, n);
        expect(e.kind == .NONE && d.day == 1 + (n - 1) * 7, tprint("friday %", n));
    }

    _, missing := Tc.nth_weekday_of_month(2024, 3, .MONDAY, 5);

    expect(missing.kind == .INVALID_VALUE, "March 2024 has only four Mondays (4, 11, 18, 25)");
} @test

nth_weekday_counts_from_the_end :: () {
    last, e := Tc.nth_weekday_of_month(2024, 3, .FRIDAY, -1);

    expect(e.kind == .NONE && last.day == 29, "last Friday");
    first_from_end, _ := Tc.nth_weekday_of_month(2024, 3, .FRIDAY, -5);

    expect(first_from_end.day == 1, "fifth from the end is the first");
    last_sunday, _ := Tc.nth_weekday_of_month(2024, 3, .SUNDAY, -1);

    expect(last_sunday.day == 31, "the month's last day");
    leap, _ := Tc.nth_weekday_of_month(2024, 2, .THURSDAY, -1);

    expect(leap.day == 29, "leap day");
    common, _ := Tc.nth_weekday_of_month(2023, 2, .TUESDAY, -1);

    expect(common.day == 28, "common February");
} @test

nth_weekday_rejects_what_does_not_exist :: () {
    // February 2023 has exactly four of each weekday.
    for day: 1..7 {
        _, e := Tc.nth_weekday_of_month(2023, 2, cast(Tc.Weekday) day, 5);
        expect(e.kind == .INVALID_VALUE, tprint("fifth weekday % of February 2023", day));
        _, e = Tc.nth_weekday_of_month(2023, 2, cast(Tc.Weekday) day, -5);
        expect(e.kind == .INVALID_VALUE, tprint("fifth weekday % from the end", day));
    }

    _, zero := Tc.nth_weekday_of_month(2024, 3, .FRIDAY, 0);

    expect(zero.kind == .INVALID_VALUE, "occurrence 0");
    _, six := Tc.nth_weekday_of_month(2024, 3, .FRIDAY, 6);

    expect(six.kind == .INVALID_VALUE, "occurrence 6");
    _, minus_six := Tc.nth_weekday_of_month(2024, 3, .FRIDAY, -6);

    expect(minus_six.kind == .INVALID_VALUE, "occurrence -6");
    _, month := Tc.nth_weekday_of_month(2024, 13, .FRIDAY, 1);

    expect(month.kind == .INVALID_VALUE, "month 13");
    _, year := Tc.nth_weekday_of_month(10000, 1, .FRIDAY, 1);

    expect(year.kind != .NONE, "year out of range");
} @test

nth_weekday_agrees_with_the_weekday_of_the_result :: () {
    for year: 2023..2025 {
        for month: 1..12 {
            for day: 1..7 {
                for n: 1..4 {
                    d, e := Tc.nth_weekday_of_month(year, month, cast(Tc.Weekday) day, n);
                    expect(e.kind == .NONE && cast(s64) Tc.weekday(d) == day && (d.day - 1) / 7 == n - 1, tprint("% % % %", year, month, day, n));
                    from_end, e2 := Tc.nth_weekday_of_month(year, month, cast(Tc.Weekday) day, -n);
                    expect(e2.kind == .NONE && cast(s64) Tc.weekday(from_end) == day && (Tc.month_length(year, month) - from_end.day) / 7 == n - 1, tprint("end % % % %", year, month, day, n));
                }
            }
        }
    }
} @test

instants_from_micros_and_nanos :: () {
    t, e := Tc.timestamp_from_micros(1500000);

    expect(e.kind == .NONE && t.seconds == 1 && t.nanoseconds == 500000000, "micros");
    t, e = Tc.timestamp_from_micros(-1500000);
    expect(e.kind == .NONE && t.seconds == -1 && t.nanoseconds == -500000000, "negative micros keep the seconds' sign");
    t, e = Tc.timestamp_from_micros(-1);
    expect(e.kind == .NONE && t.seconds == 0 && t.nanoseconds == -1000, "a microsecond before the epoch");
    t, e = Tc.timestamp_from_micros(0);
    expect(e.kind == .NONE && t.seconds == 0 && t.nanoseconds == 0, "epoch");

    t, e = Tc.timestamp_from_nanos(1500000000);
    expect(e.kind == .NONE && t.seconds == 1 && t.nanoseconds == 500000000, "nanos");
    t, e = Tc.timestamp_from_nanos(-1500000001);
    expect(e.kind == .NONE && t.seconds == -1 && t.nanoseconds == -500000001, "negative nanos");
    t, e = Tc.timestamp_from_nanos(-1);
    expect(e.kind == .NONE && t.seconds == 0 && t.nanoseconds == -1, "a nanosecond before the epoch");

    // The whole s64 range of nanoseconds (about 292 years either side of 1970) is inside the supported years.
    max_ns: s64 = 0x7fffffffffffffff;

    t, e = Tc.timestamp_from_nanos(max_ns);
    expect(e.kind == .NONE && t.seconds == 9223372036 && t.nanoseconds == 854775807, "largest nanosecond count");
    t, e = Tc.timestamp_from_nanos(-max_ns - 1);
    expect(e.kind == .NONE && t.seconds == -9223372036 && t.nanoseconds == -854775808, "smallest nanosecond count");
    t, e = Tc.timestamp_from_micros(max_ns);
    expect(e.kind != .NONE, "that many microseconds is past year 9999");
} @test

units_agree_with_each_other :: () {
    for value: s64.[0, 1, -1, 999, -999, 1000, 123456789, -123456789, 86400000000] {
        from_micros, e1 := Tc.timestamp_from_micros(value);
        from_nanos, e2 := Tc.timestamp_from_nanos(value * 1000);

        expect(e1.kind == .NONE && e2.kind == .NONE && from_micros.seconds == from_nanos.seconds && from_micros.nanoseconds == from_nanos.nanoseconds, tprint("micros % vs nanos", value));
        millis, e3 := Tc.timestamp_from_millis(value / 1000);

        expect(e3.kind == .NONE && millis.seconds == value / 1000000, "millis");
    }
} @test

span_negate_and_abs :: () {
    s := Tc.Span.{ years = 1, months = -2, weeks = 3, days = -4, hours = 5, minutes = -6, seconds = 7, milliseconds = -8, microseconds = 9, nanoseconds = -10 };
    n := Tc.span_negate(s);

    expect(n.years == -1 && n.months == 2 && n.weeks == -3 && n.days == 4 && n.hours == -5 && n.minutes == 6 && n.seconds == -7 && n.milliseconds == 8 && n.microseconds == -9 && n.nanoseconds == 10, "every field flips");
    back := Tc.span_negate(n);

    expect(back.years == 1 && back.nanoseconds == -10, "negating twice");

    zero := Tc.span_abs(.{});

    expect(zero.years == 0 && zero.nanoseconds == 0, "zero");
    positive := Tc.span_abs(.{ hours = 3 });

    expect(positive.hours == 3, "positive stays");
    negative := Tc.span_abs(.{ hours = -3 });

    expect(negative.hours == 3, "negative flips");
    // The sign of a span is the sign of its largest nonzero unit.
    mixed := Tc.span_abs(.{ hours = -1, minutes = 30 });

    expect(mixed.hours == 1 && mixed.minutes == -30, "leading unit decides");
    mixed = Tc.span_abs(.{ hours = 1, minutes = -30 });
    expect(mixed.hours == 1 && mixed.minutes == -30, "leading positive keeps all");
    tail := Tc.span_abs(.{ nanoseconds = -1 });

    expect(tail.nanoseconds == 1, "only the last unit set");
} @test

durations_from_clock_spans :: () {
    d, e := Tc.duration_from_span(.{ hours = 1, minutes = 1, seconds = 1, milliseconds = 1, microseconds = 1, nanoseconds = 1 });

    expect(e.kind == .NONE && d.seconds == 3661 && d.nanoseconds == 1001001, "all clock units");
    d, e = Tc.duration_from_span(.{ hours = -1, nanoseconds = 5 });
    expect(e.kind == .NONE && d.seconds == -3599 && d.nanoseconds == -999999995, "mixed signs normalize with the seconds' sign");
    d, e = Tc.duration_from_span(.{});
    expect(e.kind == .NONE && d.seconds == 0 && d.nanoseconds == 0, "empty");

    for span: Tc.Span.[.{ years = 1 }, .{ months = 1 }, .{ weeks = 1 }, .{ days = 1 }] {
        _, err := Tc.duration_from_span(span);
        expect(err.kind == .RELATIVE_REQUIRED, tprint("calendar span %", it_index));
    }
} @test

zoned_values_follow_their_zone :: () {
    o, _ := Tc.offset(-5 * 3600);
    zone := Tc.time_zone_fixed(o);
    instant, _ := Tc.timestamp_from_seconds(1720000000);
    z := Tc.zoned_date_time(instant, zone);

    expect(z.offset.seconds == -18000 && z.timestamp.seconds == 1720000000, "fixed offset");

    utc := Tc.zoned_date_time(instant, Tc.time_zone_utc());

    expect(utc.offset.seconds == 0, "utc");

    now, e := Tc.zoned_date_time_now(Tc.time_zone_utc());

    expect(e.kind == .NONE && now.timestamp.seconds > 1700000000, "clock is after 2023");
    wall := Tc.to_civil(now.zone, now.timestamp);

    expect(wall.date.year >= 2024, "civil year");
} @test @skip_on(.WASM, reason = "the interpreter's wasm host has no wall clock")
