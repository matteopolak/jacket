#import "Basic";
PT :: #import "Extensions/Time";

pattern_formatting :: () {
    wall := PT.Date_Time.{ .{ 2024, 2, 29 }, .{ 15, 4, 5, 123000000 } };
    b: String_Builder;

    defer free_buffers(*b);
    e := PT.format(*b, wall, "%Y-%m-%d %A %b %j %G-W%V-%u %I:%M:%S %p %.f %f %_d %-m %%");

    assert(e.kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    assert(text == "2024-02-29 Thursday Feb 060 2024-W09-4 03:04:05 PM .123 123000000 29 2 %", text);
    parsed, pe := PT.parse_format(PT.Date_Time, "%Y-%m-%d %H:%M:%S%.f", "2024-02-29 15:04:05.123");

    assert(pe.kind == .NONE && PT.equal(parsed, wall));
    iso, ie := PT.parse_format(PT.Date, "%G-W%V-%u", "2020-W53-5");

    assert(ie.kind == .NONE && iso.year == 2021 && iso.month == 1 && iso.day == 1);
    ordinal, oe := PT.parse_format(PT.Date, "%Y %j", "2024 060");

    assert(oe.kind == .NONE && ordinal.month == 2 && ordinal.day == 29);
    _, conflict := PT.parse_format(PT.Date, "%Y-%m-%d %j", "2024-02-29 061");

    assert(conflict.kind != .NONE);
    _, missing := PT.parse_format(PT.Date, "%m-%d", "02-29");

    assert(missing.kind != .NONE);
    t, te := PT.parse_format(PT.Timestamp, "%Y-%m-%d %H:%M:%S %:z", "2024-02-29 15:04:05 +05:30");

    assert(te.kind == .NONE && PT.to_civil(PT.time_zone_fixed(.{ 19800 }), t).time.hour == 15);
} @test

pattern_negative_and_clock :: () {
    b: String_Builder;

    defer free_buffers(*b);
    e := PT.format(*b, PT.Date.{ -1, 1, 1 }, "%Y");

    assert(e.kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    assert(text == "-0001", text);
    clock, ce := PT.parse_format(PT.Time_Of_Day, "%I:%M %p", "01:30 PM");

    assert(ce.kind == .NONE && clock.hour == 13);
    _, bad := PT.parse_format(PT.Date, "%G-W%V-%-u", "2024-W01-9999");

    assert(bad.kind != .NONE);
} @test

pattern_conflicts_and_epoch :: () {
    _, bad := PT.parse_format(PT.Timestamp, "%s %Y-%m-%d %H:%M", "0 1970-01-01 01:00");

    assert(bad.kind != .NONE);
    _, weekday := PT.parse_format(PT.Date, "%Y-%m-%d %u", "2024-02-29 5");

    assert(weekday.kind != .NONE);
    _, year := PT.parse_format(PT.Date, "%Y %G-W%V-%u", "2023 2024-W01-1");

    assert(year.kind != .NONE);
    t, e := PT.parse_format(PT.Timestamp, "%s%.f", "-1.5");

    assert(e.kind == .NONE && t.seconds == 0 && t.nanoseconds == -500000000);
} @test

space_is_not_a_directive :: () {
    clock := PT.Time_Of_Day.{ 1, 2, 3, 0 };
    b: String_Builder;

    defer free_buffers(*b);
    e := PT.format(*b, clock, "% ");

    assert(e.kind == .SYNTAX && e.message == "unknown pattern directive");
    _, pe := PT.parse_format(PT.Date, "% ", "2024-01-01");

    assert(pe.kind == .SYNTAX && pe.message == "unknown pattern directive");
} @test

pattern_signed_years :: () {
    old := PT.Date.{ -44, 3, 15 };
    b: String_Builder;

    defer free_buffers(*b);
    e := PT.format(*b, old, "%Y-%m-%d");

    assert(e.kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    back, pe := PT.parse_format(PT.Date, "%Y-%m-%d", text);

    assert(pe.kind == .NONE && PT.equal(back, old), text);
    compact, ce := PT.parse_format(PT.Date, "%Y%m%d", "-00440315");

    assert(ce.kind == .NONE && PT.equal(compact, old));
    week, we := PT.parse_format(PT.Date, "%G-W%V-%u", "-0044-W11-2");

    assert(we.kind == .NONE && week.year == -44);
    iso, ie := PT.parse_format(PT.Date, "%Y-%m-%d", "-000044-03-15");

    assert(ie.kind == .NONE && PT.equal(iso, old));
    plus, ue := PT.parse_format(PT.Date, "%Y-%m-%d", "+002024-02-29");

    assert(ue.kind == .NONE && plus.year == 2024);
} @test

// `%Z` reads UTC and GMT as offset zero, beside a numeric offset too, so `%z %Z` output reads back.
pattern_universal_abbreviations :: () {
    for text: string.["2024-01-01 00:00 UTC", "2024-01-01 00:00 GMT"] {
        stamp, e := PT.parse_format(PT.Timestamp, "%Y-%m-%d %H:%M %Z", text);
        assert(e.kind == .NONE && stamp.seconds == 1704067200, text);
    }

    for text: string.["2024-01-01 00:00 +0000 UTC", "2024-01-01 00:00 +0000 GMT"] {
        stamp, e := PT.parse_format(PT.Timestamp, "%Y-%m-%d %H:%M %z %Z", text);
        assert(e.kind == .NONE && stamp.seconds == 1704067200, text);
        _, ne := PT.parse_format(PT.Zoned_Date_Time, "%Y-%m-%d %H:%M %z %Z", text);
        assert(ne.kind == .NONE, text);
    }

    named, ue := PT.parse_format(PT.Zoned_Date_Time, "%Y-%m-%d %H:%M %Q %Z", "2024-01-01 00:00 UTC GMT");

    assert(ue.kind == .NONE && named.offset.seconds == 0);

    epoch, _ := PT.timestamp_from_seconds(0);
    b: String_Builder;

    defer free_buffers(*b);
    assert(PT.format(*b, epoch, "%Y-%m-%d %H:%M %z %Z").kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    back, be := PT.parse_format(PT.Timestamp, "%Y-%m-%d %H:%M %z %Z", text);

    assert(be.kind == .NONE && back.seconds == 0, text);

    // An offset other than zero is neither.
    _, wrong := PT.parse_format(PT.Timestamp, "%Y-%m-%d %H:%M %z %Z", "2024-01-01 00:00 +0100 UTC");

    assert(wrong.kind == .INVALID_VALUE);
    _, offset_only := PT.parse_format(PT.Offset, "%z %Z", "+0100 GMT");

    assert(offset_only.kind == .INVALID_VALUE);
} @test
