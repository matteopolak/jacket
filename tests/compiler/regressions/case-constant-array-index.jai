// A `case` value may index a constant array with a constant, including an array a `#run` makes and an
// enum value as the index.
#import "Basic";

Kind :: enum {
    ALPHA;
    BETA;
    GAMMA;
}

KIND_NAMES :: #run kind_names();

kind_names :: () -> [3] string {
    return .["alpha", "beta", "gamma"];
}

LETTERS :: string.["x", "y"];

classify :: (name: string) -> int {
    if name == {
        case KIND_NAMES[Kind.ALPHA]; return 1;
        case KIND_NAMES[Kind.BETA]; return 2;
        case KIND_NAMES[Kind.GAMMA]; return 3;
        case; return 0;
    }
}

letter :: (name: string) -> int {
    if name == {
        case LETTERS[0]; return 10;
        case LETTERS[1]; return 20;
        case; return -1;
    }
}

main :: () {
    print("% % % % % % %\n", classify("alpha"), classify("beta"), classify("gamma"), classify("delta"), letter("x"), letter("y"), letter("z"));
    assert(classify("alpha") == 1);
    assert(classify("beta") == 2);
    assert(classify("gamma") == 3);
    assert(classify("delta") == 0);
    assert(letter("x") == 10);
    assert(letter("y") == 20);
    assert(letter("z") == -1);
}
// Cites: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 3:07:15], [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:38]
