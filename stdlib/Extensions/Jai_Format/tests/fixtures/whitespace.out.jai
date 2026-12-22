// Tabs, and a non-breaking space before a token, are whitespace. A `.5` written against a
// cast is a number.
main :: () {
    x := 1;
    y := x + 1;
    z := y;

    half := cast(float) .5;
    wide := cast(float64) .25 + half;
    whole := 1.;
}
