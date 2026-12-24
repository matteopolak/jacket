// A test framework. A test is a procedure with a `@test` note, found at compile time and run by
// `jacket test`. The `expect*` checks report a failure and let the test go on; the `require*`
// ones report it and return from the test. [assert_that] checks a value against a matcher,
// `@cases` and `@property` run a test over a list or over generated inputs, and
// [expect_snapshot] compares output with a stored file.
//
// ```jai,no_run
// #import "Extensions/Testing";
//
// parses_numbers :: (t: *Test) {
//     value, ok := string_to_int("42");
//     require(ok);
//     expect_equal(value, 42);
// } @test
// ```
//
// A test runs with a context allocator that fails it on a leak or a bad free, and with temporary
// storage reset first.

// True when `jacket test` or `jacket bench` compiles the program, false in every other build. Use it
// to add checks or helpers that only tests need: `#if TESTING { ... }` is not compiled in a normal
// build, and the editor shows the arm as inactive, not as dead code.
//
// ```jai,no_run
// #import "Basic";
// #import "Extensions/Testing";
//
// #if TESTING {
//     assert_invariants :: (items: [] int) {
//         for items assert(it >= 0);
//     }
// }
//
// push :: (items: *[..] int, value: int) {
//     array_add(items, value);
//     #if TESTING assert_invariants(items.*);
// }
// ```
//
// `jacket test` sets it where it imports this module, through the module's program parameters
// (`#import "Extensions/Testing"()(TESTING = true)`), so a program that sets it itself gets the
// same.
#module_parameters()(TESTING := false);

// The test that is running. `name` is `parent/child` inside a subtest.
Test :: struct {
    name: string;
    failed: bool;
    skipped: bool;

    // Private to the module.
    parent: *Test;
    cleanups: [..] Cleanup;
    temp_dir: string;
    snapshots: s64;
}

// The benchmark that is running (`bench.jai`). A `@bench` procedure measures a `for b { ... }` loop.
Bench :: struct {
    bytes_per_iteration: s64;
    items_per_iteration: s64;

    // Private to the module.
    iterations: s64;
    started: Apollo_Time;
    paused_at: Apollo_Time;
    paused_nanoseconds: s64;
    elapsed: s64;
    paused: bool;
    paused_clock: bool;
    looped: bool;
    counter: *Counter;
    wants_instructions: bool;
}

// Prints a line to the test's output, which `jacket test` shows when the test fails.
//
// ```jai,no_run
// reports_progress :: (t: *Test) {
//     log(t, "step % of %", 1, 3);
// }
// ```
//
// - t: the running test.
// - format: the format string, as for `tprint`.
// - args: the values to print into it.
log :: (t: *Test, format: string, args: ..Any) {
    text := tprint(format, ..args);

    if events {
        add_event("log", text);
        return;
    }

    print("%\n", text);
}

// Ends the test as skipped, from the procedure it is written in.
//
// ```jai,no_run
// needs_a_gpu :: (t: *Test) {
//     skip(t, "no GPU on this machine");
// } @test
// ```
//
// - t: the running test.
// - reason: why it is skipped; shown in the report.
skip :: (t: *Test, reason := "") #expand {
    mark_skipped(t, reason);
    `return;
}

// Marks the test as failed and lets it go on.
//
// ```jai,should_fail
// fail(t, "this never worked");
// ```
//
// - t: the running test.
// - message: what to report.
// - loc: where the check is written, shown when it fails. Leave the default.
fail :: (t: *Test, message := "failed", loc := #caller_location) {
    report_failure(loc, message);
}

// The test or subtest that is running, or null outside one. A helper uses it to [cleanup] after
// the test that called it.
//
// ```jai
// assert(current_test() != null); // an example runs as a test
// ```
current_test :: () -> *Test {
    return current;
}

// How many checks have failed in this program, for one that runs its checks by itself instead of
// through `run_tests`. Failures an interceptor takes are not counted.
//
// ```jai
// assert(failed_check_count() == 0);
// ```
failed_check_count :: () -> int {
    return failed_checks;
}

// Receives a failed check in place of the runner.
Failure_Interceptor :: #type (loc: Source_Code_Location, message: string);

// Hands every later failed check to `interceptor`, which neither fails the test nor counts, and
// returns the one before. Null gives failures back to the runner. For testing checks themselves.
//
// ```jai
// seen: int;
// take :: (loc: Source_Code_Location, message: string) {
//     print("%\n", message);
// }
// previous := intercept_failures(take);
// expect(false, "shown, not failed");
// intercept_failures(previous);
// ```
//
// - interceptor: what to call, or null.
intercept_failures :: (interceptor: Failure_Interceptor) -> Failure_Interceptor {
    previous := failure_interceptor;
    failure_interceptor = interceptor;
    return previous;
}

// A directory for this test's files. `jacket test` creates it and deletes it after a pass
// (`--keep-temp` keeps it); subtests share their test's directory.
//
// ```jai,no_run
// #import "File";
//
// writes_a_file :: (t: *Test) {
//     path := tprint("%/out.txt", temp_dir(t));
//     expect(write_entire_file(path, "hi"));
// } @test
// ```
//
// - t: the running test, or any of its subtests.
// - loc: where the call is written, shown if the test was given no directory. Leave the default.
temp_dir :: (t: *Test, loc := #caller_location) -> string {
    root := t;
    while root.parent root = root.parent;
    if !root.temp_dir report_failure(loc, "temp_dir: no directory was given to this test; run it with `jacket test`");
    return root.temp_dir;
}

// Calls `callback(data)` when the test ends, after its body; the last registered runs first.
//
// ```jai,no_run
// uses_a_buffer :: (t: *Test) {
//     buffer := alloc(1024);
//     cleanup(t, (data: *void) {
//         free(data);
//     }, buffer);
// } @test
// ```
//
// - t: the running test.
// - callback: called with `data` when the test ends.
// - data: passed to `callback`.
cleanup :: (t: *Test, callback: (data: *void), data: *void = null) {
    array_add(*t.cleanups, .{ callback, data });
}

// Runs `body` as the subtest `name`, reported and filtered as `test/name`. Returns whether it
// passed.
//
// ```jai
// passed := run(t, "addition", (t: *Test) {
//     expect_equal(1 + 1, 2);
// });
// assert(passed);
// ```
//
// - t: the parent test.
// - name: the subtest's name.
// - body: the subtest.
run :: (t: *Test, name: string, body: (t: *Test)) -> bool {
    return run_subtest(t, name, body, null, null);
}

// `run` with `data` passed on to `body`, for table tests:
//
// ```jai
// Case :: struct {
//     name: string;
//     left: int;
//     right: int;
//     sum: int;
// }
//
// check_case :: (t: *Test, data: *Case) {
//     expect_equal(data.left + data.right, data.sum);
// }
//
// cases := Case.[.{ "small", 1, 2, 3 }, .{ "large", 40, 2, 42 }];
// for cases run(t, it.name, check_case, *it);
// ```
//
// - t: the parent test.
// - name: the subtest's name.
// - body: the subtest, called with `data`.
// - data: handed to `body`.
run :: (t: *Test, name: string, body: (t: *Test, data: *$T), data: *T) -> bool {
    return run_subtest(t, name, null, cast((t: *Test, data: *void)) body, data);
}

#load "checks.jai";
#load "cases.jai";
#load "matchers.jai";
#load "snapshots.jai";
#load "property.jai";
#load "shrink.jai";
#load "compile_time.jai";
#load "compare.jai";
#load "tracking.jai";
#load "tally.jai";
#load "cuts.jai";
#load "runner.jai";
#load "bench.jai";

#scope_module

Cleanup :: struct {
    callback: (data: *void);
    data: *void;
}

#import "Basic";
#if OS != .NONE #import "File";
Instructions :: #import "Extensions/System";

// How the test program ends and reads its command line: a board has no `exit` or process
// arguments of its own (`Extensions/Embedded`).
#if OS == .NONE {
    Embedded :: #import "Extensions/Embedded";

    leave :: (status: s32) {
        Embedded.exit(status);
    }

    command_line :: () -> [] string {
        return Embedded.arguments();
    }
} else {
    leave :: (status: s32) {
        exit(status);
    }

    command_line :: () -> [] string {
        return get_command_line_arguments();
    }
}
