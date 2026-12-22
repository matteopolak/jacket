#import "Basic";

SOURCE :: "40 + 8 - 6";

main :: () {
    total := 0;
    number := 0;
    sign := 1;

    for SOURCE {
        if is_digit(it) {
            number = number * 10 + (it - #char "0");
        } else if it == #char "+" || it == #char "-" {
            total += sign * number;
            sign = ifx it == #char "+" then 1 else -1;
            number = 0;
        }
    }

    total += sign * number; // the last number has no operator after it

    print("% = %\n", SOURCE, total);
}
