// Tween, Spring and the generic interpolation procedures: stepping, finishing, retargeting, edge
// cases, and use with a user type and with the color types.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Ease";
Color :: #import "Extensions/Color";

advance_runs_to_the_end_and_stops :: () {
    tw := make_tween(0.0, 10.0, 2.0);

    expect_equal(advance(*tw, 0.5), 2.5);
    expect(!finished(tw));
    expect_equal(advance(*tw, 1.5), 10.0);
    expect(finished(tw));
    expect_equal(advance(*tw, 5), 10.0);
    expect_equal(tw.elapsed, 2.0);
} @test

negative_time_rewinds_to_the_start :: () {
    tw := make_tween(0.0, 10.0, 2.0);

    advance(*tw, 1);
    expect_equal(advance(*tw, -0.5), 2.5);
    expect_equal(advance(*tw, -5), 0.0);
    expect_equal(progress(tw), 0.0);
} @test

a_tween_without_duration_is_already_finished :: () {
    tw := make_tween(3.0, 7.0, 0.0);

    expect(finished(tw));
    expect_equal(value(tw), 7.0);
    expect_equal(progress(tw), 1.0);
    expect_equal(advance(*tw, 0.1), 7.0);
} @test

tween_applies_its_easing :: () {
    tw := make_tween(0.0, 100.0, 1.0, in_quad);
    expect_equal(advance(*tw, 0.5), 25.0);
    expect_equal(advance(*tw, 0.5), 100.0);
} @test

reset_restarts_without_changing_the_goal :: () {
    tw := make_tween(2.0, 6.0, 1.0);

    advance(*tw, 1);
    reset(*tw);
    expect(!finished(tw));
    expect_equal(value(tw), 2.0);
    expect_equal(tw.end, 6.0);
} @test

retarget_continues_from_the_current_value :: () {
    tw := make_tween(0.0, 10.0, 1.0);

    advance(*tw, 0.5);
    retarget(*tw, 20);
    expect_equal(tw.start, 5.0);
    expect_equal(tw.end, 20.0);
    expect_equal(tw.duration, 1.0);
    expect_equal(value(tw), 5.0);

    retarget(*tw, 0, 4);
    expect_equal(tw.duration, 4.0);
} @test

tween_and_interpolate_work_on_floats :: () {
    expect_equal(interpolate(0.0, 8.0, 0.25), 2.0);
    expect_equal(interpolate(cast(float64) 10, 20, 0.5), 15.0);
    expect_equal(tween(0.0, 8.0, 3), 8.0);
    expect_equal(tween(0.0, 8.0, -1), 0.0);

    moving := make_tween(0.0, 4.0, 2.0, out_quad);

    expect_equal(advance(*moving, 1.0), 3.0);
} @test

colors_can_be_tweened_and_damped :: () {
    black := Color.Linear_Rgb.{ 0, 0, 0 };
    white := Color.Linear_Rgb.{ 1, 1, 1 };

    tw := make_tween(black, white, 1.0);
    half := advance(*tw, 0.5);

    expect_equal(half.g, 0.5);

    c := damp(black, white, 10, 0.1);

    expect(c.r > 0.6 && c.r < 0.64);
    expect_equal(c.r, c.b);

    faded := tween(Color.Linear_Rgba.{ 1, 0, 0, 0 }, Color.Linear_Rgba.{ 1, 0, 0, 1 }, 0.25);

    expect_equal(faded.a, 0.25);
} @test

a_spring_settles_on_a_color :: () {
    follow := make_spring(Color.Linear_Rgb.{ 0, 0, 0 }, 12);
    target := Color.Linear_Rgb.{ 1, 0.5, 0.25 };
    shown: Color.Linear_Rgb;

    for 0..179 shown = update(*follow, target, 1.0 / 60);

    expect(shown.r > 0.9999 && shown.r < 1.0001, tprint("r %", shown.r));
    expect(shown.g > 0.4999 && shown.g < 0.5001, tprint("g %", shown.g));
    expect(shown.b > 0.2499 && shown.b < 0.2501, tprint("b %", shown.b));
} @test

Point :: struct {
    x: float32;
    y: float32;
}

operator + :: (a: Point, b: Point) -> Point {
    return .{ a.x + b.x, a.y + b.y };
}

operator - :: (a: Point, b: Point) -> Point {
    return .{ a.x - b.x, a.y - b.y };
}

operator * :: (a: Point, s: float32) -> Point {
    return .{ a.x * s, a.y * s };
}

a_vector_type_of_your_own_can_be_tweened_and_sprung :: () {
    from := Point.{ 0, 0 };
    to := Point.{ 10, 20 };

    slide := make_tween(from, to, 1.0, out_cubic);
    at := advance(*slide, 0.5);

    expect_equal(at.x, 8.75);
    expect_equal(at.y, 17.5);

    follow := make_spring(from, 12);
    shown: Point;

    for 0..179 shown = update(*follow, to, 1.0 / 60);

    expect(shown.x > 9.999 && shown.x < 10.001, tprint("x %", shown.x));
    expect(shown.y > 19.999 && shown.y < 20.001, tprint("y %", shown.y));
} @test

a_spring_keeps_its_momentum_when_the_target_moves :: () {
    s := make_spring(0.0, 4);
    for 0..9 update(*s, 10, 1.0 / 60);

    speed := s.velocity;

    expect(speed > 0);

    // Retargeting back does not stop it at once: it keeps moving up for a moment.
    update(*s, 0, 1.0 / 60);
    expect(s.velocity > 0 && s.velocity < speed);
} @test

a_spring_with_zero_time_stays_put :: () {
    s := make_spring(3.0, 10);
    s.velocity = 4;
    expect_equal(update(*s, 9, 0), 3.0);
    expect_equal(s.velocity, 4.0);
} @test

damp_with_zero_time_stays_put_and_is_exact_for_large_steps :: () {
    expect_equal(damp(3.0, 9, 5, 0), 3.0);
    far := damp(3.0, 9, 100, 10);
    expect_equal(far, 9.0);
} @test

remap_and_inverse_lerp_handle_a_degenerate_range :: () {
    expect_equal(inverse_lerp(2, 2, 7), 0.0);
    expect_equal(remap(7, 2, 2, 10, 20), 10.0);
    expect_equal(remap(5, 0, 10, 100, 0), 50.0);
    expect_equal(remap_clamped(-5, 0, 10, 100, 0), 100.0);
} @test
