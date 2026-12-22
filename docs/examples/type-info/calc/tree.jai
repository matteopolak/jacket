#import "Basic";
#import "Calc"(SHOW_TREE = true);

main :: () {
    result, _ := calculate("max(2, width) * 3", .[.{ "width", 4 }], .[]);
    print("= %\n", result);
}
