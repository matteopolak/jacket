#import "Basic";
#import "Color_Interpolation";

main :: () {
    h, s, v := rgb_to_hsv(1, 0, cast(float) 1.0e-8);
    print("% % %\n", h, s, v);
}

// Ours: a hue stays below 360 when rounding would reach it
//= stdout
//| 0 1 1
