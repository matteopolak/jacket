#import "Basic";
#import "Calc";
#import "String";

INPUT :: #string END
2 + 3 * 4
10 / 4
$1 - $2
max($1, $2, width) * 2.5
2 * (3 +
depth + 1
END

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    history: [..] float64;
    defer array_free(history);

    for split(trim(INPUT), "\n") {
        // Everything one line allocates comes from temporary storage.
        value, error := calculate(it, variables, history,, allocator = temp);

        if error {
            print("%\n", error);
        } else {
            array_add(*history, value);
            print("$% = %\n", history.count, value);
        }

        reset_temporary_storage();
    }

    value, error := calculate("($1 + $2) / 3", variables, history,, allocator = temp, calc_trace = true);
    print("= %\n", value);

    print("history, newest first:\n");
    for < history print("  $% = %\n", it_index + 1, it);
}
