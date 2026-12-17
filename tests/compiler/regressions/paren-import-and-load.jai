// `#import` and `#load` also take their string in parentheses: `#import("M")`, `#load("f")`.
#import("Basic");
#load("support/paren-loaded.jai");

Plain :: #import("Rules_Plain")();

main :: () {
    assert(loaded_value() == 7);
    assert(Plain.answer == 42);
    print("ok\n");
}
// Cites: [@ksnnacar/enet-jai, examples/example.jai:3]
