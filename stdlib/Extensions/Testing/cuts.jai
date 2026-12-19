// Truncation sweeps: trying every prefix of an input decodes it again once per byte, which grows with the square
// of its size, so a large input is cut at its edges and at evenly spaced offsets instead.

// Whether a sweep over the prefixes of a `count`-byte input tries the prefix of `length` bytes (0 to `count - 1`).
// The first and last `edge` lengths are always tried, and so is every length of an input shorter than about
// 2 * `samples`; a longer input is cut at about `samples` evenly spaced lengths between.
//
// ```jai
// #import "Extensions/Testing";
//
// tried := 0;
//
// for length: 0..999 {
//     if !sampled_cut(length, 1000) continue;
//     tried += 1;
// }
//
// assert(tried < 200);
// assert(sampled_cut(0, 1000) && sampled_cut(999, 1000) && !sampled_cut(501, 1000) && sampled_cut(70, 100));
// ```
sampled_cut :: (length: s64, count: s64, edge := 32, samples := 97) -> bool {
    if length < edge || length >= count - edge return true;

    return length % max(1, count / samples) == 0;
}
