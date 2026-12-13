#import "Extensions/Testing";
#load "../main.jai";

adds_numbers :: () {
    expect_equal(add(2, 3), 5);
} @test
