#import "Basic";

SOURCE :: "12 + 30 - 2";

main :: () {
    total := 0;
    number := 0;
    op := #char "+";

    for c: SOURCE {
        if c >= #char "0" && c <= #char "9" {
            number = number * 10 + (c - #char "0");
        } else if c == #char "+" || c == #char "-" {
            if op == #char "+" then total += number;
            else total -= number;
            op = c;
            number = 0;
        }
    }

    if op == #char "+" then total += number;
    else total -= number;

    print("% = %\n", SOURCE, total);
}
