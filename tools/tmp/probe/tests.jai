#import "Extensions/Testing";
#import "Basic";

adds :: (t: *Test) {
    left := 2;
    sum := left + 3;
    expect(sum == 5);
} @Test
