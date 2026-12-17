Parcel :: struct(T: Type, capacity: u64) {
    value: T;
}

write :: (p: *Parcel($T, $count), value: T) {
    p.value = value;
}

main :: () {
    p: Parcel(int, 20);
    write(*p, 1);
}
// Cites: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:25:04], [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:04:00]
