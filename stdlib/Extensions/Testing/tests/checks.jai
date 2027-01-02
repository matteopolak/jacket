// The checks: what passes, and the message of what does not.
#import "Basic";
#import "Extensions/Testing";

Point :: struct {
    x, y: s32;
}

true_passes :: () {
    expect(true);
    expect(expect(1 + 1 == 2), "expect returns whether it held");
} @Test

Mode :: enum u8 {
    IDLE;
    WAITING;
}

Access :: enum_flags {
    READ;
    WRITE;
}

enum_values_compare_with_a_bare_member_name :: () {
    mode := Mode.WAITING;

    expect_equal(mode, .WAITING);
    expect_equal(mode, Mode.WAITING);
    expect_equal(Mode.IDLE, .IDLE, "starting mode");
    expect_equal(Access.READ | Access.WRITE, .READ | .WRITE);
    require_equal(mode, .WAITING);
    require_equal(mode, Mode.WAITING);
} @Test

a_wrong_member_name_fails :: () {
    expect_equal(Mode.IDLE, .WAITING);
} @Test @ShouldFail(WAITING)

expect_formats_its_message :: () {
    expect(false, "% of %", 2, "three");
} @Test @ShouldFail(2 of three)

require_formats_its_message_and_returns :: () {
    require(false, "case %", 7);
    expect(false, "not reached");
} @Test @ShouldFail(case 7)

an_escaped_percent_sign_is_written :: () {
    expect(false, "50\% done");
} @Test @ShouldFail(50% done)

a_message_without_arguments_is_shown_as_it_is :: () {
    message := "50% off";
    expect(false, message);
} @Test @ShouldFail(50% off)

a_message_with_arguments_is_formatted :: () {
    expect(false, "% of %", 1, 2);
} @Test @ShouldFail(1 of 2)

false_fails_with_its_message :: () {
    expect(false, "custom_message");
} @Test @ShouldFail(custom_message)

numbers_of_any_width_compare_by_value :: () {
    expect_equal(cast(u8) 7, 7);
    expect_equal(cast(s64) -1, cast(s8) -1);
    expect_equal(2.5, 2.5);
} @Test

integers_and_floats_compare_by_value :: () {
    fourteen: float64 = 14;

    expect_equal(fourteen, 14);
    expect_equal(14, cast(float32) 14);
    expect_equal(cast(u8) 3, 3.0);
    expect_equal(-2, -2.0);
    expect_equal(0, -0.0);
    expect_equal(float64.[1, 2], s64.[1, 2]);
    expect_equal(cast(u64) 9223372036854775808, 9223372036854775808.0);
    assert_that(fourteen, is(14));
    assert_that(cast(float32) 0.5, is(cast(float64) 0.5));
} @Test

a_comparison_of_an_integer_and_a_float_loses_no_precision :: () {
    // 2^53 + 1 has no float64, and rounding it would make these equal.
    two_to_53 := cast(float64) 9007199254740992;

    assert_that(9007199254740993, not(is(two_to_53)));
    assert_that(9007199254740993, greater_than(two_to_53));
    assert_that(two_to_53, less_than(9007199254740993));
    assert_that(cast(u64) 0xFFFF_FFFF_FFFF_FFFF, less_than(18446744073709551616.0));
    assert_that(cast(s64) 0x8000_0000_0000_0000, is(-9223372036854775808.0));
    assert_that(3, not(is(3.5)));
    assert_that(3, less_than(3.5));
    assert_that(-3, greater_than(-3.5));
    assert_that(0, greater_than(-0.5));
    assert_that(-1, not(is(cast(u64) 0xFFFF_FFFF_FFFF_FFFF)));

    zero := 0.0;
    nan := zero / zero;

    assert_that(0, not(is(nan)));
    assert_that(0, not(less_than(nan)));
} @Test

a_fraction_is_not_the_integer_below_it :: () {
    expect_equal(14.5, 14);
} @Test @ShouldFail(want:)

strings_arrays_and_structs_compare_by_value :: () {
    expect_equal(tprint("a%", "b"), "ab");
    expect_equal(s32.[1, 2, 3], s32.[1, 2, 3]);
    dynamic: [..] s32;
    dynamic.allocator = temp;
    array_add(*dynamic, 1, 2, 3);
    expect_equal(dynamic, s32.[1, 2, 3]);
    expect_equal(Point.{ 1, 2 }, Point.{ 1, 2 });
} @Test

different_numbers_fail :: () {
    expect_equal(3, 4);
} @Test @ShouldFail(want:)

a_message_leads_the_difference :: () {
    expect_equal(3, 4, "point");
} @Test @ShouldFail(point)

a_message_is_not_needed_to_pass :: () {
    expect_equal(3, 3, "never shown");
} @Test

different_strings_point_at_the_first_difference :: () {
    expect_equal("abcd", "abXd");
} @Test @ShouldFail(byte)

different_lines_are_diffed :: () {
    expect_equal("one\ntwo\nthree\n", "one\n2\nthree\n");
} @Test @ShouldFail(+++)

different_arrays_name_the_element :: () {
    expect_equal(s32.[1, 2, 3], s32.[1, 5, 3]);
} @Test @ShouldFail([1])

different_lengths_say_so :: () {
    expect_equal(s32.[1, 2], s32.[1, 2, 3]);
} @Test @ShouldFail(missing)

different_structs_name_the_member :: () {
    expect_equal(Point.{ 1, 2 }, Point.{ 1, 3 });
} @Test @ShouldFail(.y)

different_types_say_so :: () {
    expect_equal("1", 1);
} @Test @ShouldFail(string)

near_values_pass :: () {
    expect_near(0.1 + 0.2, 0.3, 1.0e-9);
} @Test

far_values_fail :: () {
    expect_near(1.0, 2.0, 0.5);
} @Test @ShouldFail(within)

pointers :: () {
    value := 1;
    expect_not_null(*value);
    nothing: *int;
    expect_null(nothing);
} @Test

require_returns :: () {
    reached := false;
    inner :: (reached: *bool) {
        require(false, "stopped_here");
        reached.* = true;
    }

    inner(*reached);
    expect(!reached, "require went on");
} @Test @ShouldFail(stopped_here)

an_assert_fails_the_test :: () {
    assert(false, "asserted");
} @Test @ShouldFail(asserted)

a_known_failure :: () {
    expect(false);
} @Test @Xfail

narrow_negatives_widen_by_value :: () {
    expect_equal(cast(s8) -2, -2);
    expect_equal(cast(s16) -300, cast(s64) -300);
    expect_equal(cast(s32) 5, cast(u8) 5);
} @Test

signed_and_unsigned_differ_when_negative :: () {
    expect_equal(cast(s8) -1, cast(u8) 255);
} @Test @ShouldFail(want:)
