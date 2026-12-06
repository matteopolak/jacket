// Cleanup can only be deferred to a block of the procedure that is still open.
ROOT :: #scope_current;

main :: () {
    defer,scope(ROOT) {}
}
