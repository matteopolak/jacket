// test: only(.LINUX)
// Ours: a window too large for X is refused with a null window, not an X error that ends the program
#import "Basic";
#import "Window_Creation";

main :: () {
    none: Window_Type;

    assert(create_window(65536, 100, "too wide") == none);
    assert(create_window(100, 65536, "too tall") == none);

    window := create_window(65535, 100, "widest");

    assert(window != none);
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
