#import "Basic";
#import "Calc"(SHOW_TOKENS = true);

main :: () {
    result, _ := calculate("2 * (width + 1)", .[.{ "width", 4 }], .[]);
    print("= %\n", result);
}
