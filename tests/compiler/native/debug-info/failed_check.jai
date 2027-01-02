// Ours: the debug information jaic writes for a failed check
// Native debug information fixture (crates/jaic-cli/tests/debug_info/checks.rs): two bounds
// checks in one procedure, so that each has to say its own line. The second one fails.
#import "Basic";

at :: (values: [] int, index: int) -> int {
    first := values[index - 8];
    second := values[index];
    return first + second;
}

main :: () {
    values: [9] int;
    print("%\n", at(values, 9));
}
