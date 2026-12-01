#import "Basic";

K :: cast(s8) 0xff;

main :: () {
    folded: float64 = cast(float64) cast(float32) 724.301127;
    shifted :: -((cast(s32) -14) >> 29);
    print("% % % %\n", folded, shifted, K == -1, K < -2);
}
