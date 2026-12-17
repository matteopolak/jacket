Parcel :: struct(T: Type, capacity: u64) {
    value: T;
}

fixed :: (p: *Parcel($T, 21)) {}

main :: () {
    p: Parcel(int, 20);
    fixed(*p);
}
// Cites: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:25:22], [@jblow-stream-2021-06-24-bugsnax-little-old-place-where, 4:36:26]
