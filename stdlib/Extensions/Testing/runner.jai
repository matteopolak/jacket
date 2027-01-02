// Running tests. The program `jacket test` builds starts in `run_registered_tests` with the table of every
// `@Test` the Discovery plugin found.
//
// Command line of a test program:
//     (nothing)              run every test here, one after another, and print a summary
//     --list                 print a `case` record (test, case) to standard output per case of
//                            each `@Cases` test, and run nothing
//     --run NAME...          run these tests (`test` or `test/subtest`; a test named with several
//                            subtests runs once, with each) and report to jacket
//     --temp DIR             with --run: the I-th test's directory is DIR/I
//     --dir DIR              change to DIR before running. `jaic -interp` starts a program in its
//                            main file's folder; not available on wasm
//     --accept               snapshots that differ or are new replace the stored ones
//     --args-from-stdin      alone: block until standard input ends, then take the arguments from
//                            it, one per line (a program that is started before it is known what
//                            to run); it first writes a `waiting` record; not available on wasm
//     --seed N               the seed property tests start from
//     --bench NAME...        measure these benchmarks and print a `bench` record each to standard
//                            output; --samples N, --warmup MS and --measure-ms MS change the run
//
// With `--run`, results go to jacket as records on standard error: `\x02` kind, fields after
// `\x1f`, then `\x03`. A `start` record is also written to standard output, so jacket can tell
// whose output follows.

// One test of a program's own list, for [run_tests]: a name to print and a procedure to run.
//
// ```jai
// adds_up :: () {
//     expect_equal(1 + 1, 2);
// }
//
// run_tests(.[.{ "adds up", adds_up }]);
// ```
Test_Case :: struct {
    name: string;
    run: ();
}

// One entry of the table `jacket test` builds: a test's name, procedure, source location and flags.
Registered_Test :: struct {
    name: string;
    body: (t: *Test);
    location: Source_Code_Location;
    flags: Test_Flags;
}

// How a test is run.
Test_Flags :: enum_flags u32 {
    ALLOW_LEAKS;
    CASES; // a `@Cases` test: its body is `run_cases`
}

// Runs a program's own tests one after another, prints a line for each and a summary, and exits
// with status 1 when a check failed. A test fails as under `jacket test`, by a failed `expect` or
// any other check of this module; the command line is the program's, and leaks are not checked.
// A test may run a list of its own. Temporary storage goes back to where it was after each test, so
// what the caller has there stays.
//
// ```jai
// adds_up :: () {
//     expect_equal(1 + 1, 2);
// }
//
// main :: () {
//     run_tests(.[.{ "adds up", adds_up }]);
// }
// ```
//
// - cases: the tests to run.
run_tests :: (cases: [] Test_Case) {
    // Inside a test, `context.allocator` is that test's tracker.
    if !current runner_allocator = context.allocator;

    passed, failed, skipped := 0, 0, 0;

    for cases {
        mark_coverage(it.name);

        entry := Registered_Test.{ name = it.name, flags = .ALLOW_LEAKS };
        test := run_case(*entry, "", it.run);

        if test.failed failed += 1;
        else if test.skipped skipped += 1;
        else passed += 1;
    }

    summarize(passed, failed, skipped);
}

// The entry point of the program `jacket test` builds: runs the tests and benchmarks its command
// line selects.
//
// - cases: the collected tests.
// - benches: the collected benchmarks.
run_registered_tests :: (cases: [] Registered_Test, benches: [] Bench_Case) {
    runner_allocator = context.allocator;

    arguments := command_line();

    if arguments.count == 2 && arguments[1] == "--args-from-stdin" arguments = arguments_from_stdin(arguments[0]);

    names: [..] string;
    bench_names: [..] string;
    bench_settings: Bench_Settings;
    benching := false;
    temp_root := "";
    listing := false;
    // `--only`: the named tests, reported to a person.
    selecting := false;
    i := 1;

    while i < arguments.count {
        argument := arguments[i];
        if argument == "--list" {
            listing = true;
        } else if argument == "--temp" && i + 1 < arguments.count {
            i += 1;
            temp_root = arguments[i];
        } else if argument == "--dir" && i + 1 < arguments.count {
            i += 1;
            enter(arguments[i]);
        } else if argument == "--accept" {
            accepting = true;
        } else if argument == "--seed" && i + 1 < arguments.count {
            i += 1;
            seed_text := arguments[i];
            value, ok := string_to_int(seed_text, 10, u64);

            if !ok {
                print("--seed takes a whole number, not '%'\n", seed_text, to_standard_error = true);
                leave(2);
            }

            run_seed = value;
            seed_given = true;
        } else if argument == "--run" {
            reporting = true;
        } else if argument == "--only" {
            selecting = true;
        } else if argument == "--bench" {
            benching = true;
        } else if benching && i + 1 < arguments.count && (argument == "--samples" || argument == "--warmup" || argument == "--measure-ms") {
            i += 1;
            value, ok := string_to_int(arguments[i], 10, s64);

            if !ok || value < 1 {
                print("% takes a positive whole number, not '%'\n", argument, arguments[i], to_standard_error = true);
                leave(2);
            }

            if argument == "--samples" bench_settings.samples = value;
            else if argument == "--warmup" bench_settings.warmup_ms = value;
            else bench_settings.measure_ms = value;
        } else if benching {
            array_add(*bench_names, argument);
        } else if reporting || selecting {
            array_add(*names, argument);
        } else {
            print("unknown argument: %\nusage: [--list] [--accept] [--seed N] [--run|--only NAME... [--temp DIR]]\n", argument, to_standard_error = true);
            leave(2);
        }

        i += 1;
    }

    #if OS == .NONE {
        // There is no clock to start from: a fixed seed, which `--seed` changes.
        if !seed_given run_seed = 1;
    } else {
        if !seed_given run_seed = cast(u64) to_nanoseconds(current_time_consensus()) % 1_000_000_000;
    }

    if listing {
        // The body of a `@Cases` test is `run_cases`, which names its cases instead of running them.
        listing_cases = true;

        for cases {
            if !(it.flags & .CASES) continue;

            lister: Test;
            lister.name = it.name;
            it.body(*lister);
        }

        return;
    }

    if benching {
        for name: bench_names {
            found: *Bench_Case;
            for *benches if it.name == name found = it;

            if !found {
                record("missing", name);
                continue;
            }

            #if OS == .NONE {
                print("benchmarks need a clock, which this target has none of\n", to_standard_error = true);
                leave(2);
            } else {
                run_bench(found, bench_settings);
            }
        }

        return;
    }

    if !reporting && !selecting {
        run_everything(cases);
        return;
    }

    // A test named more than once (`t/a`, `t/b`) runs once, with every subtest asked for; the
    // I-th test is the I-th distinct one named.
    started: [..] string;
    passed, failed, skipped := 0, 0, 0;

    for name: names {
        top := split_path(name);
        seen := false;

        for started if it == top seen = true;

        if seen continue;

        array_add(*started, top);
        found: *Registered_Test;

        for *cases if it.name == top found = it;

        paths: [..] string;
        whole := false;

        for other: names {
            other_top, other_rest := split_path(other);

            if other_top != top continue;

            if !found record("missing", other);
            else if !other_rest whole = true;
            else array_add(*paths, other_rest);
        }

        if !found continue;

        if whole array_reset(*paths);

        requested = paths;
        temp := ifx temp_root then tprint("%/%", temp_root, started.count - 1) else "";

        mark_coverage(name);
        test := run_case(found, temp);

        if test.failed failed += 1;
        else if test.skipped skipped += 1;
        else passed += 1;
    }

    // Records tell jacket each result; a person is told the counts.
    if selecting summarize(passed, failed, skipped);
}

// Runs `body` as a test that prints nothing of its own: a failed check prints its message, and
// the program exits with status 1. `jacket test` runs a doc comment's example with it.
//
// - body: the example to run.
run_example :: (body: (t: *Test)) {
    runner_allocator = context.allocator;
    quiet = true;
    example := Registered_Test.{ name = "example", body = body, flags = .ALLOW_LEAKS };
    test := run_case(*example, "");

    if test.failed leave(1);
}

#scope_module

// The seed property tests start from: `--seed`, else one drawn from the clock.
run_seed: u64;
seed_given := false;
// Whether the runner's own lines (`test ... ok`, the summary) are left out.
quiet := false;
// Whether results go to jacket as records (`--run`) or to a person (no arguments).
reporting := false;
// Whether `run_cases` names its cases (`--list`) instead of running them.
listing_cases := false;
// The subtest paths asked for under the test that runs (`a/b` asks for `b` under `a`); none
// runs every subtest.
requested: [] string;
current: *Test;
// What the runner's own records (tests, subtests) come from: never a test's tracker.
runner_allocator: Allocator;
current_case: *Registered_Test;
// The handlers `assertion_failed` stands in for, the innermost test's first. The last one stays when its test ends.
assertion_handlers: *Assertion_Handler;

Assertion_Handler :: struct {
    proc: type_of(context.assertion_failed);
    above: *Assertion_Handler; // of the test that runs this one's list
}

// What [intercept_failures] set, and the failed checks counted so far.
failure_interceptor: Failure_Interceptor;
failed_checks := 0;

report_failure :: (loc: Source_Code_Location, message: string) {
    if failure_interceptor {
        failure_interceptor(loc, message);
        return;
    }

    test := current;
    if !test {
        failed_checks += 1;
        // A check outside a test (in a cleanup that outlived it, or in a program that never
        // started one): say so rather than lose it.
        print("%:%: % (outside a test)\n", loc.fully_pathed_filename, loc.line_number, message, to_standard_error = true);

        return;
    }

    if capturing {
        // A property is trying inputs: only whether this one failed matters.
        trial_failed = true;
        return;
    }

    failed_checks += 1;

    while test {
        test.failed = true;
        test = test.parent;
    }

    if reporting {
        record("fail", current.name, loc.fully_pathed_filename, tprint("%", loc.line_number), message);
    } else if events {
        add_event("fail", loc.fully_pathed_filename, tprint("%", loc.line_number), message);
    } else if quiet {
        print("%:%: %\n", loc.fully_pathed_filename, loc.line_number, indented(message), to_standard_error = true);
    } else {
        print("    %:%: %\n", loc.fully_pathed_filename, loc.line_number, indented(message), to_standard_error = true);
    }
}

mark_skipped :: (t: *Test, reason: string) {
    t.skipped = true;
    if reporting record("skip", t.name, reason);
    else if events add_event("skip", reason);
}

run_cleanups :: (t: *Test) {
    i := t.cleanups.count - 1;
    while i >= 0 {
        c := t.cleanups[i];
        c.callback(c.data);
        i -= 1;
    }

    array_reset(*t.cleanups);
}

// Tells jacket the cases of the test being listed (`--list`).
list_case_names :: (t: *Test, names: [] string) {
    for names write_record(false, "case", t.name, it);
}

running_location :: () -> Source_Code_Location {
    if current_case return current_case.location;
    return .{};
}

run_subtest :: (t: *Test, name: string, body: (t: *Test), body_with_data: (t: *Test, data: *void), data: *void) -> bool {
    path := tprint("%/%", t.name, name);
    if !wanted(path) return true;

    child := New(Test,, runner_allocator);
    child.name = copy_string(path,, runner_allocator);
    child.parent = t;
    outer := current;

    current = child;
    begin(child.name);
    mark_coverage(child.name);
    if body body(child);
    else body_with_data(child, data);

    run_cleanups(child);
    // What runs after the subtest is its test's again.
    mark_coverage(t.name);
    current = outer;
    finish(child);

    return !child.failed;
}

#scope_file

Wasm_Host :: #import "internal/bindings/wasm-host";

// A program built with `-coverage` is told where each test starts, so the lines it ran can be
// listed per test. Other builds do not mention the runtime.
#if _JAIC_COVERAGE {
    jaic_coverage_mark :: Wasm_Host.jaic_coverage_mark;
}

mark_coverage :: (name: string) {
    #if _JAIC_COVERAGE jaic_coverage_mark(name.data, name.count);
}

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api/kernel";
} else #if OS != .WASM && OS != .NONE {
    #import "internal/libc";
}

// What standard input holds up to its end. The call blocks in the system until jacket writes the
// arguments and closes the pipe, so a process that waits costs nothing.
read_standard_input :: () -> string {
    #if OS == .WASM || OS == .NONE {
        assert(false, "`--args-from-stdin` is not available on this target");
        return "";
    } else {
        builder: String_Builder;
        buffer: [4096] u8;

        while true {
            count: s64;

            #if OS == .WINDOWS {
                got: u32;
                handle := Windows_Api.GetStdHandle(.STD_INPUT_HANDLE);
                if Windows_Api.ReadFile(handle, buffer.data, buffer.count, *got, null) == 0 break;
                count = got;
            } else {
                count = c_read(0, buffer.data, cast(u64) buffer.count);
            }

            if count <= 0 break;

            append(*builder, string.{ count, buffer.data });
        }

        return builder_to_string(*builder,, runner_allocator);
    }
}

// The program's name, then the lines standard input holds.
arguments_from_stdin :: (program: string) -> [] string {
    // Tells jacket that the program compiled and is waiting, so a compile error is not taken
    // for a test run that stopped.
    write_record(false, "waiting");

    text := read_standard_input();

    arguments: [..] string;

    array_add(*arguments, program);
    start := 0;

    position := 0;

    while position < text.count {
        if text[position] == #char "\n" {
            if position > start array_add(*arguments, string.{ position - start, text.data + start });
            start = position + 1;
        }

        position += 1;
    }

    return arguments;
}

split_path :: (name: string) -> (string, string) {
    for name {
        if it == #char "/" return string.{ it_index, name.data }, string.{ name.count - it_index - 1, name.data + it_index + 1 };
    }

    return name, "";
}

// Whether the subtest at `path` (`test/a/b`) runs, given what was asked for.
wanted :: (path: string) -> bool {
    if !requested.count return true;

    _, below := split_path(path);

    for requested {
        // Either one names the other or a subtest below it.
        shorter := ifx below.count < it.count then below else it;
        longer := ifx below.count < it.count then it else below;

        if string.{ shorter.count, longer.data } != shorter continue;

        if longer.count == shorter.count || longer[shorter.count] == #char "/" return true;
    }

    return false;
}

record :: (kind: string, fields: ..string) {
    write_record(to_standard_error = true, kind = kind, ..fields);
}

write_record :: (to_standard_error: bool, kind: string, fields: ..string) {
    builder: String_Builder;
    builder.allocator = temp;
    append(*builder, "\x02");
    append(*builder, kind);

    for fields {
        append(*builder, "\x1f");

        for c: cast([] u8) it {
            append(*builder, ifx c == 0x02 || c == 0x03 || c == 0x1f then #char "?" else c);
        }
    }

    append(*builder, "\x03");
    write_builder(*builder, to_standard_error = to_standard_error);
}

begin :: (name: string) {
    if !reporting return;
    record("start", name);
    // The same mark on standard output tells jacket whose output follows.
    write_record(false, "start", name);
}

finish :: (t: *Test) {
    status := ifx t.failed then "fail" else ifx t.skipped then "skip" else "pass";

    if reporting {
        record("end", t.name, status);
    } else if !quiet {
        print("test % ... %\n", t.name, ifx t.failed then "FAILED" else ifx t.skipped then "skipped" else "ok");
    }
}

assertion_failed :: (loc: Source_Code_Location, message: string) -> bool {
    // A property keeps going after a failed assert: the input fails, and may be shrunk.
    if in_property {
        if capturing {
            trial_failed = true;
        } else {
            report_failure(loc, ifx message then tprint("assertion failed: %", message) else "assertion failed");
        }

        return false;
    }

    // Run by hand, the usual handler prints the stack trace and stops the program.
    // In a list that a test runs, the usual handler can lead back here, for the handler of the test above.
    if !reporting && !quiet {
        handler := assertion_handlers;
        if handler.above assertion_handlers = handler.above;
        defer assertion_handlers = handler;

        return handler.proc(loc, message);
    }

    // Under jacket the failure's place is the report: the test ends here, and jacket runs the
    // tests after it in a new program.
    report_failure(loc, ifx message then tprint("assertion failed: %", message) else "assertion failed");
    test := current;

    while test {
        finish(test);
        test = test.parent;
    }

    leave(1);

    return false;
}

// `plain`, when set, is the body of a case from a program's own list.
run_case :: (test_case: *Registered_Test, temp_dir: string, plain: () = null) -> *Test {
    test := New(Test,, runner_allocator);
    test.name = test_case.name;
    test.temp_dir = copy_string(temp_dir,, runner_allocator);
    // A test can run a list of its own.
    outer_test, outer_case, outer_handler := current, current_case, assertion_handlers;
    mark := get_temporary_storage_mark();

    current = test;
    current_case = test_case;
    begin(test.name);
    // The runner's own storage starts empty; a program's list runs in the storage of whoever runs it.
    if !plain reset_temporary_storage();

    tracker := start_tracking(context.allocator);

    assertion_handlers = New(Assertion_Handler,, runner_allocator);
    assertion_handlers.* = .{ context.assertion_failed, ifx outer_test then outer_handler else null };

    {
        new_context := context;
        new_context.allocator = tracking_allocator(tracker);
        new_context.assertion_failed = assertion_failed;
        push_context new_context {
            // The body may replace `context.allocator` or other fields with values that die with its
            // own frame, so the cleanups run in the context the case started with.
            {
                body_context := context;
                push_context body_context {
                    if plain plain();
                    else test_case.body(test);
                }
            }

            run_cleanups(test);
        }
    }

    finish_tracking(tracker, test_case.location, report_leaks = !(test_case.flags & .ALLOW_LEAKS));
    finish(test);
    current = outer_test;
    current_case = outer_case;
    if outer_test assertion_handlers = outer_handler;

    if plain rewind_temporary_storage(mark);
    else reset_temporary_storage();

    return test;
}

// Gives back the temporary storage used since `mark`. A test that reset the storage itself has freed what was there
// before it too, and then there is nothing to go back to.
rewind_temporary_storage :: (mark: Temporary_Storage_State) {
    now := get_temporary_storage_mark();
    page := now.top_overflow_page;

    while page && page != mark.top_overflow_page page = page.next;

    if page == mark.top_overflow_page && now.total_bytes_occupied >= mark.total_bytes_occupied {
        set_temporary_storage_mark(mark);
    } else {
        reset_temporary_storage();
    }
}

run_everything :: (cases: [] Registered_Test) {
    passed, failed, skipped := 0, 0, 0;

    for *cases {
        mark_coverage(it.name);
        test := run_case(it, "");
        if test.failed failed += 1;
        else if test.skipped skipped += 1;
        else passed += 1;
    }

    summarize(passed, failed, skipped);
}

summarize :: (passed: int, failed: int, skipped: int) {
    print("\n% passed, % failed, % skipped\n", passed, failed, skipped);
    if failed leave(1);
}

indented :: (message: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for message {
        append(*builder, it);
        if it == #char "\n" append(*builder, "    ");
    }

    return builder_to_string(*builder,, temp);
}

// `--dir`: the folder the tests read their files from.
enter :: (folder: string) {
    #if OS == .NONE {
        assert(false, "`--dir` is not available on this target");
    } else {
        if !set_working_directory(folder) {
            print("cannot change to the folder '%'\n", folder, to_standard_error = true);
            leave(2);
        }
    }
}
