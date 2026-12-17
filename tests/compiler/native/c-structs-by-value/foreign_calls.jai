// Foreign calls passing and returning C structs by value (interpreter and native).
#import "Basic";

structs :: #library "libstructs";

#load "types.jai";

main :: () {
    placed := add_placed(.{ x = 1, y = 2 }, .{ x = 10, y = 20 });

    assert(placed.x == 11 && placed.y == 22);
    assert(placed.component[0] == 11 && placed.component[1] == 22);
    print("% % % % % % % {%, %}\n", add_v2(.{ 1, 2 }, .{ 10, 20 }), scale_v3(.{ 1, 2, 3 }, 2), make_big(5), sum_big(.{ 1, 2, 3, 4 }),
        make_small(-7, 9), swap_mixed(.{ 2.5, 99 }), add_large(.{ 1, 2, 3 }, .{ 10, 20, 30 }), placed.x, placed.y);
    print("%\n", many(1, 2, 3, 4, 5, 6, 7, .{ 100, 200, 300 }, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 2));
    print("%\n", narrow_tail(1, 2, 3, 4, 5, 6, 7, 8, 1, 1, 1, 1, 1, 1, 1, 1, -3, 4, 250, -6, 7.5, 8));
}
// Ours: C structs by value on each jaic backend and in the interpreter
