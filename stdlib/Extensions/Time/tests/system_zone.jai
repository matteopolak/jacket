// time_zone_system reads TZ, then /etc/localtime. The tests set TZ and TZDIR themselves and put the
// variables back, and read a zone file written for the test, so no machine zone data is needed.

#if OS != .WINDOWS && OS != .WASM {
    #import "Basic";
    #import "File";
    #import "File_Utilities";
    #import "Extensions/Testing";
    System_Time :: #import "Extensions/Time";
    System_Env :: #import "Extensions/System";

    system_libc :: #system_library "libc"; @native(external)
    system_setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign system_libc "setenv";
    system_unsetenv :: (name: *u8) -> s32 #foreign system_libc "unsetenv";
    system_getpid :: () -> s32 #foreign system_libc "getpid";

    // The zone from the TZif example in `time_zone_from_tzif`'s documentation: one type, +02:00 "MYT".
    SYSTEM_ZONE_FILE :: u8.[
        0x54, 0x5a, 0x69, 0x66, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 4,
        0, 0, 0x1c, 0x20, 0, 0, 0x4d, 0x59, 0x54, 0,
    ];

    Saved_Variable :: struct {
        name: string;
        had: bool;
        value: string;
    }

    save_variable :: (name: string) -> Saved_Variable {
        return .{ name, System_Env.has_environment_variable(name), copy_string(System_Env.environment_variable(name)) };
    }

    restore_variable :: (saved: Saved_Variable) {
        if saved.had system_setenv(temp_c_string(saved.name), temp_c_string(saved.value), 1);
        else system_unsetenv(temp_c_string(saved.name));

        free(saved.value);
    }

    set_variable :: (name: string, value: string) {
        system_setenv(temp_c_string(name), temp_c_string(value), 1);
    }

    system_instant :: (seconds: s64) -> System_Time.Timestamp {
        instant, _ := System_Time.timestamp_from_seconds(seconds);
        return instant;
    }

    system_offset :: (zone: System_Time.Time_Zone, seconds: s64) -> s32 {
        return System_Time.offset_at(zone, system_instant(seconds)).seconds;
    }

    // A zone directory holding `Example/Zone`, in the output folder. Each process and test has its own: copies
    // of this program run side by side, and one would read the file another is writing.
    make_zone_directory :: (test: string) -> string {
        directory := tprint("%/system-zone-test/%-%", System_Env.output_directory(), system_getpid(), test);
        make_directory_if_it_does_not_exist(tprint("%/Example", directory), recursive = true);
        write_entire_file(tprint("%/Example/Zone", directory), string.{ SYSTEM_ZONE_FILE.count, SYSTEM_ZONE_FILE.data });
        return directory;
    }

    system_zone_follows_the_tz_variable :: (t: *Test) {
        tz := save_variable("TZ");
        tzdir := save_variable("TZDIR");

        defer restore_variable(tz);
        defer restore_variable(tzdir);

        zones := make_zone_directory("tz");

        defer delete_directory(zones);

        set_variable("TZDIR", zones);
        winter :: 1704067200; // 2024-01-01T00:00:00Z
        summer :: 1719792000; // 2024-07-01T00:00:00Z

        // A POSIX rule.
        set_variable("TZ", "EST5EDT,M3.2.0/2,M11.1.0/2");
        zone, e := System_Time.time_zone_system();

        expect_equal(e.kind, System_Time.Time_Error_Kind.NONE);
        expect_equal(system_offset(zone, winter), -18000);
        expect_equal(system_offset(zone, summer), -14400);
        System_Time.time_zone_free(*zone);

        // A name is a zone file below TZDIR, with or without the leading colon.
        for string.[":Example/Zone", "Example/Zone"] {
            set_variable("TZ", it);
            named, ne := System_Time.time_zone_system();

            expect_equal(ne.kind, System_Time.Time_Error_Kind.NONE, it);
            expect_equal(system_offset(named, winter), 7200, it);
            expect_equal(System_Time.abbreviation_at(named, system_instant(winter)), "MYT", it);
            System_Time.time_zone_free(*named);
        }

        // A path from the root names the zone file itself, as `TZ=:/etc/localtime` does.
        file := tprint("%/Example/Zone", zones);

        for string.[tprint(":%", file), file] {
            set_variable("TZ", it);
            at_path, pe := System_Time.time_zone_system();

            expect_equal(pe.kind, System_Time.Time_Error_Kind.NONE, it);
            expect_equal(system_offset(at_path, winter), 7200, it);
            System_Time.time_zone_free(*at_path);
        }

        set_variable("TZ", tprint(":%.missing", file));
        _, no_file := System_Time.time_zone_system();

        expect_equal(no_file.kind, System_Time.Time_Error_Kind.NOT_FOUND);

        // A variable that is set but empty means UTC, not the machine zone.
        set_variable("TZ", "");
        utc, ue := System_Time.time_zone_system();

        expect_equal(ue.kind, System_Time.Time_Error_Kind.NONE);
        expect_equal(system_offset(utc, summer), 0);
        System_Time.time_zone_free(*utc);

        // A name that leaves the zone directory, or has no file, is refused.
        set_variable("TZ", ":../../etc/passwd");
        _, bad := System_Time.time_zone_system();

        expect(bad.kind != .NONE);

        set_variable("TZ", ":Example/Missing");
        _, missing := System_Time.time_zone_system();

        expect(missing.kind != .NONE);
    } @test

    // `%Z` says which of the two readings of a repeated wall time is meant.
    pattern_abbreviation_chooses_in_a_fold :: (t: *Test) {
        tzdir := save_variable("TZDIR");

        defer restore_variable(tzdir);

        directory := make_zone_directory("fold");

        defer delete_directory(directory);

        // A version 2 file with one type, -05:00 "EST", and its rules in the footer, written as both of its blocks.
        block := u8.[
            0x54, 0x5a, 0x69, 0x66, 0x32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 4,
            0xff, 0xff, 0xb9, 0xb0, 0, 0, 0x45, 0x53, 0x54, 0,
        ];
        half := string.{ block.count, block.data };

        write_entire_file(tprint("%/Example/Eastern", directory), tprint("%1%1\nEST5EDT,M3.2.0,M11.1.0\n", half));
        set_variable("TZDIR", directory);

        format_text :: "%Y-%m-%d %H:%M %Z %Q";

        for seconds: s64.[1730611800, 1730615400] { // 01:30 EDT and, an hour later, 01:30 EST on 2024-11-03
            zone, e := System_Time.time_zone_get("Example/Eastern");

            expect_equal(e.kind, System_Time.Time_Error_Kind.NONE);

            builder: String_Builder;

            System_Time.format(*builder, System_Time.zoned_date_time(system_instant(seconds), zone), format_text);
            text := builder_to_string(*builder,, temp);

            parsed, pe := System_Time.parse_format(System_Time.Zoned_Date_Time, format_text, text);

            expect_equal(pe.kind, System_Time.Time_Error_Kind.NONE, text);
            expect_equal(parsed.timestamp.seconds, seconds, text);
            System_Time.time_zone_free(*parsed.zone);
            System_Time.time_zone_free(*zone);
        }
    } @test

    // `Z` beside a named zone gives the instant, in that zone's local time.
    zulu_is_read_in_the_named_zone :: (t: *Test) {
        tzdir := save_variable("TZDIR");

        defer restore_variable(tzdir);

        zones := make_zone_directory("zulu");

        defer delete_directory(zones);

        set_variable("TZDIR", zones);
        noon :: 1719835200; // 2024-07-01T12:00:00Z

        iso, e := System_Time.parse(System_Time.Zoned_Date_Time, "2024-07-01T12:00:00Z[Example/Zone]");

        expect_equal(e.kind, System_Time.Time_Error_Kind.NONE);
        expect_equal(iso.timestamp.seconds, noon);
        expect_equal(iso.offset.seconds, 7200);
        System_Time.time_zone_free(*iso.zone);

        text, pe := System_Time.parse_format(System_Time.Zoned_Date_Time, "%Y-%m-%d %H:%M %:z %Q", "2024-07-01 12:00 Z Example/Zone");

        expect_equal(pe.kind, System_Time.Time_Error_Kind.NONE);
        expect_equal(text.timestamp.seconds, noon);
        System_Time.time_zone_free(*text.zone);

        _, numeric := System_Time.parse_format(System_Time.Zoned_Date_Time, "%Y-%m-%d %H:%M %:z %Q", "2024-07-01 12:00 +00:00 Example/Zone");

        expect_equal(numeric.kind, System_Time.Time_Error_Kind.OFFSET_CONFLICT);
    } @test

    system_zone_without_tz_reads_the_machine_zone_file :: (t: *Test) {
        tz := save_variable("TZ");

        defer restore_variable(tz);

        system_unsetenv("TZ");
        zone, e := System_Time.time_zone_system();

        expect_equal(e.kind, System_Time.Time_Error_Kind.NONE, "/etc/localtime must be readable (install tzdata)");
        defer System_Time.time_zone_free(*zone);

        // Whatever the machine zone is, its offsets are real UTC offsets.
        for seconds: s64.[0, 1704067200, 1719792000] {
            offset := system_offset(zone, seconds);
            expect(offset >= -12 * 3600 && offset <= 14 * 3600);
        }
    } @test
}
