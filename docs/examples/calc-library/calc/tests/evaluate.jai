#import "Basic";
#import "Extensions/Testing";
#import "calc";

multiplies_before_adding :: () {
    push_allocator(temp);
    value, error := calculate("2 + 3 * 4", .[], .[]);
    expect_equal(value, 14.0);
    expect_equal(error, "");
} @test

says_what_it_expected :: (t: *Test) {
    push_allocator(temp);
    _, error := calculate("2 * (3 +", .[], .[]);
    log(t, "%", error);
    assert_that(error, ends_with("expected a number"));
} @test

Line :: struct {
    source: string;
    value: float64;
}

LINES :: Line.[
    .{ "10 / 4", 2.5 },
    .{ "2 ^ 3 ^ 2", 512 },
    .{ "max(1, 9, 4) - 1", 8 },
];

evaluates :: (source: string, value: float64) {
    push_allocator(temp);
    expect_equal(calculate(source, .[], .[]), value);
} @test @cases(LINES)

adding_agrees_with_jai :: (a: u16, b: u16) {
    push_allocator(temp);
    expect_equal(calculate(tprint("% + %", a, b), .[], .[]), cast(float64) a + cast(float64) b);
} @test @property

points_at_the_mistake :: (t: *Test) {
    push_allocator(temp);
    _, error := calculate("depth + 1", .[], .[]);
    expect_snapshot(t, error);
} @test
