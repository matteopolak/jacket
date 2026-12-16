// A procedure whose body has its own pure `#run`. Its body is checked while an outer `#run`
// executes, so the inner run starts in the middle of the outer one.
square :: (x: int) -> int {
    return x * x;
}

sixteen :: () -> int {
    return #run square(4);
}
