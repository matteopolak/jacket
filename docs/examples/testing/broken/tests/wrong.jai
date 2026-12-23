#import "Basic";
#import "Extensions/Testing";
#import "calc";

rounds_down :: () {
    push_allocator(temp);
    expect_equal(calculate("7 / 2", .[], .[]), 3.0);
} @test

forgets_to_free :: () {
    value := calculate("1 + 2", .[], .[]);
    expect_equal(value, 3.0);
} @test
