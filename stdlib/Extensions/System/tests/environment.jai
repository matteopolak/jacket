#import "Basic";
#import "String";
#import "Extensions/System";
#import "Extensions/Testing";

follows_the_variable :: (t: *Test) {
    over := environment_variable("JACKET_OUTPUT_DIR");
    directory := output_directory();

    if over.count {
        expect_equal(directory, resolve_output_directory(over));
    } else {
        expect(ends_with(directory, "/target"), tprint("% is not a target folder", directory));
    }

    expect_equal(output_path("a/b.bin"), tprint("%/a/b.bin", directory));
} @test

// A relative `JACKET_OUTPUT_DIR` is below the checkout, as the repository's tools read it, not below
// the working directory the test happens to run in.
relative_is_below_the_checkout :: (t: *Test) {
    target := resolve_output_directory("");

    expect(ends_with(target, "/target"), tprint("% is not a target folder", target));
    checkout := slice(target, 0, target.count - "/target".count);

    expect_equal(resolve_output_directory("out/x"), tprint("%/out/x", checkout));

    #if OS == .WINDOWS {
        expect_equal(resolve_output_directory("C:/out"), "C:/out");
    } else {
        expect_equal(resolve_output_directory("/out/x"), "/out/x");
    }
} @test

#if OS == .WINDOWS {
    Windows :: #import "Windows";
} else #if OS != .WASM {
    POSIX :: #import "POSIX";
}

// A variable the program sets while it runs is read back: on Windows the C runtime keeps a copy of
// the environment that such a change does not reach, so the process's own is what is read.
sees_a_variable_set_while_running :: (t: *Test) {
    #if OS == .WINDOWS {
        set :: (value: *u8) {
            Windows.SetEnvironmentVariableA("JAI_TEST_SET_LATE", value);
        }

        set("late");
        expect_equal(environment_variable("JAI_TEST_SET_LATE"), "late");
        set("");
        expect(has_environment_variable("JAI_TEST_SET_LATE"));
        expect_equal(environment_variable("JAI_TEST_SET_LATE"), "");
        // Longer than the value was a call ago, and than any small buffer.
        long := NewArray(1000, u8,, temp);
        for *long it.* = #char "x";

        long[999] = 0;
        set(long.data);
        expect_equal(environment_variable("JAI_TEST_SET_LATE").count, 999);
        set(null);
        expect(!has_environment_variable("JAI_TEST_SET_LATE"));
    } else #if OS != .WASM {
        POSIX.setenv("JAI_TEST_SET_LATE", "late", 1);
        expect_equal(environment_variable("JAI_TEST_SET_LATE"), "late");
        POSIX.unsetenv("JAI_TEST_SET_LATE");
        expect(!has_environment_variable("JAI_TEST_SET_LATE"));
    }
} @test
