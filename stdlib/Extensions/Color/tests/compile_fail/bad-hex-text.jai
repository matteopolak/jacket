// test: compile_fail("`#12345` is not a hex color; write #rgb, #rgba, #rrggbb or #rrggbbaa")
#import "Extensions/Color";

main :: () {
    c := hex("#12345");
}
