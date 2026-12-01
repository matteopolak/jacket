// A constant whose exponent is outside float32 cannot narrow implicitly, including through its name.
HUGE :: 1.0e39;

main :: () {
    value: float32 = HUGE;
}
