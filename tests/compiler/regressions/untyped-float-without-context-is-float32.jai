// An untyped float constant that meets an integer call result, or the arms of an `ifx`, with no
// context to type it is a float32, as a variable declared from it is.
#import "Basic";
#import "Math";

ticks :: () -> u64 {
    return 4000;
}

main :: () {
    seconds := ticks() / 1000.0;
    last := 0.0;
    elapsed: float32 = seconds - last;

    assert(type_of(seconds) == float32);
    assert(elapsed == 4);

    base := Vector4.{ 1, 1, 1, 1 };
    dim := true;
    scaled := base * (ifx dim then 0.5 else 1.0);

    assert(scaled.x == 0.5);

    picked := (ifx dim then .{ 1.0, 1.0, 1.0, 1.0 } else base) * (ifx dim then 0.25 else 1.0);

    assert(picked.w == 0.25);

    print("ok\n");
}
