#import "Basic";
#import "calc";

main :: () {
    history: [..] float64;

    for string.["6 * 7", "$1 / 4", "$3"] {
        value, error := calculate(it, .[], history);

        if error {
            print("%\n", error);
        } else {
            array_add(*history, value);
            print("$% = %\n", history.count, value);
        }
    }
}

//= stdout
//| $1 = 42
//| $2 = 10.5
//|   $3
//|   ^^ no result with that number
