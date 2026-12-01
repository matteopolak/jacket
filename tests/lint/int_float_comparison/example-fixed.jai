#import "Basic";

main :: () {
    done: s64 = 3;
    budget: float32 = 2.5;

    if cast(float32) done > budget print("over budget\n");
}
