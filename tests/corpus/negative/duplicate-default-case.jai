// A switch has one `case;`: a second one would leave the first unreachable.
main :: () {
    n := 1;
    if n == {
        case;
            n = 2;
        case;
            n = 3;
    }
}
