#import "Basic";

main :: () {
    total: u128 = 0;
    for 1..10 total += cast(u64) it;
    print("%\n", total);
}
