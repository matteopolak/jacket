// rules: ext.8
// `%` is not an operator on `long double` (whether it is wide or float64 itself).
Long_Double :: #jaic_type long_double;
main :: () {
    x: Long_Double = 7;
    y := x % 2;
}
