// test: only(.LINUX,.MACOS,.WINDOWS)
// A zero divisor stops the program as it does for every other integer type.
#import "Basic";

main :: () {
    a := U128.{ 5, 1 };
    b := U128.{ 0, 0 };

    print("before\n");
    q := a / b;

    print("not reached %\n", q.low);
}

// Cites: [@bhattaraiashish/pixl, modules/Raddbg/example.jai:63]
//= stdout
//| before
//= exit 1
