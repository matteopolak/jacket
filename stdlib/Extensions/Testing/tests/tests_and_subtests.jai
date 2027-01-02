// The `*Test` procedures: subtests, skips, cleanups and the temporary directory.
#import "Basic";
#import "File";
#import "Extensions/Testing";

Case :: struct {
    input: string;
    length: s64;
}

CASES :: Case.[.{ "", 0 }, .{ "a", 1 }, .{ "abc", 3 }];

subtests_pass :: (t: *Test) {
    passed := run(t, "inner", (t: *Test) {
        expect(true);
    });

    expect(passed);

    for CASES {
        run(t, tprint("length_%", it.length), (t: *Test, c: *Case) {
            expect_equal(c.input.count, c.length);
        }, *it);
    }
} @Test

a_failed_subtest_fails_its_test :: (t: *Test) {
    passed := run(t, "inner", (t: *Test) {
        expect(false, "inner_failed");
    });
    expect(!passed);
} @Test @ShouldFail(inner_failed)

skipping :: (t: *Test) {
    skip(t, "not here");
    expect(false, "went on after skip");
} @Test

failing_by_hand :: (t: *Test) {
    fail(t, "by_hand");
} @Test @ShouldFail(by_hand)

cleanups_run_last_first :: (t: *Test) {
    order: [..] int;
    order.allocator = temp;
    // A subtest's cleanups run when it ends.
    run(t, "registers", (t: *Test, order: *[..] int) {
        cleanup(t, (data: *void) {
            array_add(cast(*[..] int) data, 1);
        }, order);
        cleanup(t, (data: *void) {
            array_add(cast(*[..] int) data, 2);
        }, order);
        expect_equal(order.count, 0);
    }, *order);
    expect_equal(order, int.[2, 1]);
} @Test

each_test_gets_a_temporary_directory :: (t: *Test) {
    dir := temp_dir(t);

    require(dir != "");
    path := tprint("%/file.txt", dir);

    expect(write_entire_file(path, "hello"));
    text, ok := read_entire_file(path,, temp);

    expect(ok);
    expect_equal(text, "hello");
} @Test

logging :: (t: *Test) {
    log(t, "value is %", 42);
} @Test

// The inner list's records are the runner's own: they are not leaks of the test that runs it.
a_test_runs_a_list_of_its_own :: (t: *Test) {
    kept := tprint("kept %", 12345);

    run_tests(.[.{ tprint("inner %", 1), () {
        free(alloc(tprint("inner %", 1).count));
    } }]);

    other := tprint("other %", 67890);

    expect_equal(kept, "kept 12345");
    expect_equal(other, "other 67890");
    expect(current_test() == t);

    // Nor are the records of a subtest that comes after it.
    expect(run(t, "after", (t: *Test) {
        expect(true);
    }));
} @Test
