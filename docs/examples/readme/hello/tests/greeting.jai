#import "Basic";
#import "Extensions/Testing";

greets_by_name :: () {
    greeting := tprint("Hello from %!", "hello");
    expect_equal(greeting, "Hello from hello!");
} @test
