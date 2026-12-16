// Indexing and arithmetic whose lowering depends on the runtime checks.
pick :: (items: [] int, at: int) -> int {
    return items[at] + at;
}
