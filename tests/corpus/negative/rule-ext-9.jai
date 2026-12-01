// rules: ext.9
// An s128 converts to `long double` only through an explicit cast, as no format holds every value.
Long_Double :: #jaic_type long_double;
main :: () {
    n: s128 = 7;
    x: Long_Double = n;
}
