// Adds up a history of results.
total :: (history: [] float64) -> float64 {
    sum: float64;
    count := 0;
    for history sum+=it;
    return sum;
}
