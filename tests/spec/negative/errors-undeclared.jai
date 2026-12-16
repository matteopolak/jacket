#import "Basic";

main :: () {
    x := ship_v_shot_target_angle;
    print("%\n", x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `ship_v_shot_target_angle`"
