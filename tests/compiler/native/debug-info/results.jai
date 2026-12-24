// Ours: the debug information jaic writes for procedure results
// Native debug information fixture (crates/jaic-cli/tests/debug_info/results.rs): procedures
// with a result, none and several.
#import "Basic";

Vec2 :: struct { x: float; y: float; }

whole :: (a: int, b: int) -> int { return a + b; }
half :: (value: float) -> float { return value / 2; }
corner :: () -> Vec2 { return .{1, 2}; }
nothing :: () {}
pair :: () -> u8, s16 { return 3, 4; }

main :: () {
    nothing();
    first, second := pair();
    print("% % % % %\n", whole(2, 3), half(5), corner(), first, second);
}
