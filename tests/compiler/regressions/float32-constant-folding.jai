// Constants of type `float32` fold in `float32`: each folded expression equals the same expression
// on variables, including where rounding drops bits or overflows.
// Ours: a constant expression has the value it has at run time.
#import "Basic";

ONE: float : 1.0;
EDGE: float : 16777216.0;
ODD: float : 16777217;
TENTH: float : 0.1;
FIFTH: float : 0.2;
HUGE: float : 3.0e38;

SUM :: EDGE + ONE + ONE;
DIFFERENCE :: EDGE + ONE - EDGE;
INEXACT :: TENTH + FIFTH == 0.3;
ROUNDED :: ODD == 16777217;
NEXT :: cast(int) (ODD + 1);
OVERFLOWED :: HUGE * 10;
CASTED :: cast(float) 0.1 + cast(float) 0.2 == 0.3;
WIDENED :: cast(float64) (TENTH * 3);
MIXED :: cast(int) (cast(s64) 16777217 + cast(float) 0);

main :: () {
    one: float = 1.0;
    edge: float = 16777216.0;
    odd: float = 16777217;
    tenth: float = 0.1;
    fifth: float = 0.2;
    huge: float = 3.0e38;
    whole: s64 = 16777217;
    zero: float = 0;

    assert(SUM == edge + one + one);
    assert(DIFFERENCE == edge + one - edge);
    assert(INEXACT == (tenth + fifth == 0.3));
    assert(ROUNDED == (odd == 16777217));
    assert(NEXT == cast(int) (odd + 1));
    assert(OVERFLOWED == huge * 10);
    assert(CASTED == (tenth + fifth == 0.3));
    assert(WIDENED == cast(float64) (tenth * 3));
    assert(MIXED == cast(int) (whole + zero));
}
