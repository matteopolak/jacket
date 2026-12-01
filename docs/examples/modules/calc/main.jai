#import "Basic";
#import "Calc";

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];

    for string.["max(width, height) - min(width, height)", "abs(3 - width) * 2", "sqrt(4)"] {
        result, error := calculate(it, variables,, temp);
        if error print("%:\n%\n", it, error);
        else print("% = %\n", it, result);
        reset_temporary_storage();
    }
}
