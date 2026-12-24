// A test that runs a list of tests of its own: a failed assert in either reaches the program's handler once, and the
// temporary strings made before the inner list last through it.
#import "Basic";
#import "Extensions/Testing";

main :: () {
    context.assertion_failed = (loc: Source_Code_Location, message: string) -> bool {
        print("assert: %\n", message);
        return false;
    };

    // The names are temporary strings too.
    run_tests(.[.{ tprint("list %", 1), runs_a_list }, .{ tprint("list %", 2), runs_a_list_under_its_own_handler }]);
}

asserts :: () {
    scratch := tprint("scratch %", 0);
    assert(false, "in the inner list after %", scratch);
}

runs_a_list :: () {
    kept := tprint("kept %", 12345);

    run_tests(.[.{ tprint("inner %", 1), asserts }, .{ tprint("inner %", 2), asserts }]);

    other := tprint("other %", 67890);

    print("% %\n", kept, other);
    assert(false, "in the outer list");
}

outer_handler: type_of(context.assertion_failed);

runs_a_list_under_its_own_handler :: () {
    outer_handler = context.assertion_failed;

    context.assertion_failed = (loc: Source_Code_Location, message: string) -> bool {
        print("wrapped ");
        return outer_handler(loc, message);
    };

    run_tests(.[.{ "inner", asserts }]);
    assert(false, "in the outer list");
}

//= stdout
//| assert: in the inner list after scratch 0
//| test inner 1 ... ok
//| assert: in the inner list after scratch 0
//| test inner 2 ... ok
//|
//| 2 passed, 0 failed, 0 skipped
//| kept 12345 other 67890
//| assert: in the outer list
//| test list 1 ... ok
//| wrapped assert: in the inner list after scratch 0
//| test inner ... ok
//|
//| 1 passed, 0 failed, 0 skipped
//| wrapped assert: in the outer list
//| test list 2 ... ok
//|
//| 2 passed, 0 failed, 0 skipped
