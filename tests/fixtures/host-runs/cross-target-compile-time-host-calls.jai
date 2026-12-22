// What a plain `#run` of a cross build may ask of the machine compiling, whatever it runs: the
// clock and calendar, sleeping, memory, the
// environment, what the
// machine is made of and secure random bytes.
#import "Basic";
System :: #import "Extensions/System";
Machine :: #import "System";

#if OS == .WINDOWS {
    Windows :: #import "Windows";
    Utf8 :: #import "Windows_Utf8";
}

#run {
    stamp := current_time_consensus();

    assert(stamp != APOLLO_TIME_INVALID, "the clock query failed");
    assert(to_calendar(stamp, .UTC).year >= 2026, "the calendar is wrong");
    assert(to_calendar(stamp, .LOCAL).year >= 2026, "the local calendar is wrong");
    sleep_milliseconds(1);

    memory := cast(*u8) alloc(1 << 20);
    memory[(1 << 20) - 1] = 7;
    assert(memory[(1 << 20) - 1] == 7);
    free(memory);

    // Linux and Android ask through `sysconf`, which every machine answers.
    #if OS == .LINUX || OS == .ANDROID assert(Machine.get_number_of_processors() > 0);

    assert(System.environment_variable("PATH").count > 0);

    #if OS == .WINDOWS {
        // Asked for the length first, then for the value.
        size := Windows.GetEnvironmentVariableW(Utf8.utf8_to_wide("PATH"), null, 0);
        value := NewArray(size, u16);

        assert(size > 1);
        assert(Windows.GetEnvironmentVariableW(Utf8.utf8_to_wide("PATH"), value.data, size) == size - 1);
        array_free(value);
    }

    bytes: [32] u8;

    assert(System.random_bytes(bytes), "the system has no random bytes");
}

main :: () {}
