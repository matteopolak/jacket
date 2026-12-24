// The number written must fit the unsigned type, named or not.
MAX :: 0xFFFF_FFFF_FFFF_FFFF;
TENTH :: MAX / 10;
main :: () {
    count: u32 = TENTH;
}
