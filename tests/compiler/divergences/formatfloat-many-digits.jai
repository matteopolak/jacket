// formatFloat with trailing_width = 20 prints twenty digits after the point and nothing else.

#import "Basic";

main :: () {
    x: float32 = 0.1; // exactly 0.100000001490116119384765625
    s := tprint("%", formatFloat(x, trailing_width = 20));

    print("[%] (want [0.10000000149011611938])\n", s);
    assert(s == "0.10000000149011611938"); // correctly rounded at the twentieth digit, no padding
    print("ok\n");
}
