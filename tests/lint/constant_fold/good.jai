#import "Basic";

K :: cast(s8) 0xff;

main :: () {
    d: float64 = 724.301127;
    runtime := cast(float64) cast(float32) d;
    exact := cast(float64) cast(float32) 0.5;
    n: s32 = -14;
    shifted := -(n >> 29);
    y: s8 = K;

    print("% % % % % % %\n", runtime, exact, shifted, y == -1, K == 3, 7 == -1, -(5 >> 1));
}
