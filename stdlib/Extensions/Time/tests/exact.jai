#import "Basic";
Exact :: #import "Extensions/Time";

exact_normalization :: () {
    d, e := Exact.signed_duration(1, -1);

    assert(e.kind == .NONE && d.seconds == 0 && d.nanoseconds == 999999999);
    _, bad := Exact.signed_duration(9223372036854775807, 1000000000);

    assert(bad.kind != .NONE);
    t, te := Exact.timestamp_from_millis(-1);

    assert(te.kind == .NONE && t.seconds == 0 && t.nanoseconds == -1000000);
    wall := Exact.to_civil(Exact.time_zone_utc(), t);

    assert(wall.date.year == 1969 && wall.time.second == 59 && wall.time.nanosecond == 999000000);
    copy, ce := Exact.to_timestamp(Exact.time_zone_utc(), wall);

    assert(ce.kind == .NONE && Exact.equal(t, copy));
    _, min_error := Exact.to_timestamp(Exact.time_zone_utc(), Exact.Date_Time.{ .{ -9999, 1, 1 }, .{} });

    assert(min_error.kind == .OUT_OF_RANGE);
    min, me := Exact.to_timestamp(Exact.time_zone_utc(), Exact.Date_Time.{ .{ -9999, 1, 2 }, .{ 1, 59, 59, 0 } });

    assert(me.kind == .NONE);
    o, oe := Exact.offset(-93599);

    assert(oe.kind == .NONE);
    edge := Exact.to_civil(Exact.time_zone_fixed(o), min);

    assert(edge.date.year == -9999 && edge.date.day == 1);
    plus, pe := Exact.add(t, Exact.Signed_Duration.{ 1, 1 });

    assert(pe.kind == .NONE && plus.seconds == 0 && plus.nanoseconds == 999000001);
    diff := Exact.duration_between(t, plus);

    assert(diff.seconds == 1 && diff.nanoseconds == 1);
} @test

exact_text :: () {
    t, e := Exact.parse(Exact.Timestamp, "1985-04-12t23:20:50.52+02:30");

    assert(e.kind == .NONE);
    b: String_Builder;

    defer free_buffers(*b);
    fe := Exact.format(*b, t);

    assert(fe.kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    assert(text == "1985-04-12T20:50:50.52Z");
    copy, ce := Exact.parse(Exact.Timestamp, text);

    assert(ce.kind == .NONE && Exact.equal(t, copy));
    // A leap second is read as the second before it, and only the last second of a UTC day can be one.
    leap_instant, leap := Exact.parse(Exact.Timestamp, "1990-12-31T23:59:60Z");
    before, before_error := Exact.parse(Exact.Timestamp, "1990-12-31T23:59:59Z");

    assert(leap.kind == .NONE && before_error.kind == .NONE && Exact.equal(leap_instant, before));
    _, same_leap := Exact.parse(Exact.Timestamp, "1990-12-31T15:59:60-08:00");

    assert(same_leap.kind == .NONE);
    _, stray_leap := Exact.parse(Exact.Timestamp, "1990-12-31T23:58:60Z");

    assert(stray_leap.kind == .INVALID_VALUE);
    _, civil_leap := Exact.parse(Exact.Time_Of_Day, "23:59:60");

    assert(civil_leap.kind != .NONE);
    _, tail := Exact.parse(Exact.Timestamp, "2000-01-01T00:00:00Zjunk");

    assert(tail.kind == .SYNTAX && tail.offset == 20);
    _, zero := Exact.parse(Exact.Offset, "+26:00");

    assert(zero.kind != .NONE);
    now, ne := Exact.timestamp_now();

    assert(ne.kind == .NONE && now.seconds >= 1600000000);
} @test

exact_extreme_duration :: () {
    for v: Exact.Signed_Duration.[.{ -9223372036854775808, -999999999 }, .{ 9223372036854775807, 999999999 }, .{ 0, -1 }] {
        b: String_Builder;

        defer free_buffers(*b);
        e := Exact.format(*b, v);

        assert(e.kind == .NONE);
        text := builder_to_string(*b);

        defer free(text);
        copy, ce := Exact.parse(Exact.Signed_Duration, text);

        assert(ce.kind == .NONE && Exact.equal(v, copy), text);
    }
} @test

// Every offset an `Offset` holds, up to 25:59:59 either way, is read back from the text written for it.
offsets_past_a_day_read_back :: () {
    for seconds: s64.[86400, 90000, 93599, -86400, -93599] {
        o, oe := Exact.offset(seconds);

        assert(oe.kind == .NONE);
        zone := Exact.time_zone_fixed(o);
        instant, _ := Exact.timestamp_from_seconds(0);

        b: String_Builder;

        assert(Exact.format(*b, o).kind == .NONE);
        text := builder_to_string(*b,, temp);
        back, e := Exact.parse(Exact.Offset, text);

        assert(e.kind == .NONE && back.seconds == seconds, text);

        zb: String_Builder;

        assert(Exact.format(*zb, Exact.zoned_date_time(instant, zone)).kind == .NONE);
        text = builder_to_string(*zb,, temp);
        zoned, ze := Exact.parse(Exact.Zoned_Date_Time, text);

        assert(ze.kind == .NONE && zoned.offset.seconds == seconds && zoned.timestamp.seconds == 0, text);

        pb: String_Builder;

        assert(Exact.format(*pb, o, "%:z").kind == .NONE);
        text = builder_to_string(*pb,, temp);
        colon, pe := Exact.parse_format(Exact.Offset, "%:z", text);

        assert(pe.kind == .NONE && colon.seconds == seconds, text);
    }

    // An RFC 3339 timestamp's offset stays below a day.
    _, stamp := Exact.parse(Exact.Timestamp, "1970-01-01T00:00:00+24:00");

    assert(stamp.kind == .INVALID_VALUE);

    for text: string.["+26:00", "-26:00", "+99:00", "+25:60"] {
        _, e := Exact.parse(Exact.Offset, text);
        assert(e.kind != .NONE, text);
    }
} @test
