#import "Basic";

// Resolved by the `-lz` the build adds.
zlibVersion :: () -> *u8 #foreign;

main :: () {
    print("zlib %\n", to_string(zlibVersion()));
}
