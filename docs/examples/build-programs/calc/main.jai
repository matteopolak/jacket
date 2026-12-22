#import "Basic";
#import "Calc";

// TRACE and BUILT_WITH come from the build program.
#placeholder TRACE;
#placeholder BUILT_WITH;

main :: () {
    print("calc built with: %\n", BUILT_WITH);

    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    result, error := calculate("2 * max(width, height)", variables, .[],, allocator = temp, calc_trace = TRACE);

    if error print("%\n", error);
    else print("2 * max(width, height) = %\n", result);
}
