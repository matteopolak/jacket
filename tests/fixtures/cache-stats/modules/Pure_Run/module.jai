// A `#run` that only computes: the module stays cacheable.
square :: (x: int) -> int {
    return x * x;
}

nine :: #run square(3);
