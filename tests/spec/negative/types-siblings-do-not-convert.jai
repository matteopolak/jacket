#import "Basic";

Vector3 :: struct { x, y, z: float; }
Position3 :: struct { using #as v: Vector3; }
Velocity3 :: struct { using #as v: Vector3; }

main :: () {
    vel: Velocity3;
    pos: Position3 = vel;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `Position3`, found `Velocity3`"
