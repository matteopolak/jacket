// Ours: the debug information jaic writes where a procedure is entered
// Native debug information fixture (crates/jaic-cli/tests/debug_info/entry.rs): a procedure whose
// first code is the compiler's own bookkeeping and then a branch, before any statement of its own.
#import "Basic";

shown :: (number: int) { print("%\n", number); }

main :: () {
    shown(11);
}
