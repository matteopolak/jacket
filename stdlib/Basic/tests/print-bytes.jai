#import "Basic";

main :: () {
    bytes: [4] u8 = .[0, 1, 127, 255];

    print_bytes(bytes.data, bytes.count);
    print_bytes(bytes.data, 2, format_string = "[%]");
    print_bytes(null, 0);
}

// Cites: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 2:57:23]
//= stdout
//| 0 1 7f ff\x20
//| [0][1]
//|
//= stderr
