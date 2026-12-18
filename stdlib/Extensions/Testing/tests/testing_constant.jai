#import "Extensions/Testing";

// Ours: `jacket test` compiles its program with the `TESTING` program parameter set.
testing_is_true_under_jacket_test :: () {
    expect(TESTING);
} @test

code_for_tests_is_compiled_under_jacket_test :: () {
    #if TESTING {
        compiled := true;
    } else {
        compiled := false;
    }

    expect(compiled);
} @test
