"""Correctly rounded `sin`, `cos`, `tan`, `atan2`, `power`, `exp`, `exp2`, `cbrt`, `hypot` and `real_power` for generators.

`math.sin` and friends come from the platform's C library, and libraries disagree in the last bit,
so expected values made with them change between macOS and Linux. These compute in `Decimal` at
60 digits and round once, so every machine writes the same file.

    >>> sin(1.0) == 0.8414709848078965
    True
    >>> atan2(1.0, -1.0) == 2.356194490192345
    True
    >>> power(0.1, 3) == 0.0010000000000000002
    True
"""

from decimal import Decimal, localcontext
from fractions import Fraction
from functools import cache

_DIGITS = 60


@cache
def _pi() -> Decimal:
    """Pi from Machin's formula, at 60 digits (every caller works at that precision)."""

    def arctan_inverse(n: int) -> Decimal:
        x = Decimal(1) / n
        x2 = x * x
        term, total, k = x, x, 1
        while True:
            term *= -x2
            k += 2
            step = term / k
            if total + step == total:
                return total
            total += step

    return 4 * (4 * arctan_inverse(5) - arctan_inverse(239))


def _sin_cos(x: float) -> tuple[Decimal, Decimal]:
    """`sin(x)` and `cos(x)` as `Decimal`s, reducing by quarter turns first."""
    d = Decimal(x)
    half_pi = _pi() / 2
    k = int((d / half_pi).to_integral_value())
    r = d - k * half_pi
    r2 = r * r
    s, c = r, Decimal(1)
    term_s, term_c, n = r, Decimal(1), 1
    while True:
        term_s *= -r2 / ((2 * n) * (2 * n + 1))
        term_c *= -r2 / ((2 * n - 1) * (2 * n))
        if s + term_s == s and c + term_c == c:
            break
        s += term_s
        c += term_c
        n += 1
    return [(s, c), (c, -s), (-s, -c), (-c, s)][k % 4]


def sin(x: float) -> float:
    """The sine of `x` radians, correctly rounded."""
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        return float(_sin_cos(x)[0])


def cos(x: float) -> float:
    """The cosine of `x` radians, correctly rounded."""
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        return float(_sin_cos(x)[1])


def tan(x: float) -> float:
    """The tangent of `x` radians, correctly rounded."""
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        s, c = _sin_cos(x)
        return float(s / c)


def _atan(d: Decimal) -> Decimal:
    """`atan(d)` for any `d`, halving the argument until the series converges fast."""
    if d < 0:
        return -_atan(-d)
    if d > 1:
        return _pi() / 2 - _atan(1 / d)
    halvings = 0
    while d > Decimal("0.1"):
        d = d / (1 + (1 + d * d).sqrt())
        halvings += 1
    d2 = d * d
    term, total, k = d, d, 1
    while True:
        term *= -d2
        k += 2
        step = term / k
        if total + step == total:
            break
        total += step
    return total * (2**halvings)


def atan2(y: float, x: float) -> float:
    """The angle of the point `(x, y)` in `[-pi, pi]`, correctly rounded, with C's signs at zero."""
    import math

    if x == 0 or y == 0 or math.isinf(x) or math.isinf(y) or math.isnan(x) or math.isnan(y):
        return math.atan2(y, x)  # Exact cases: every C library returns the same value.
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        angle = _atan(Decimal(y) / Decimal(x))
        if x < 0:
            angle += _pi() if y > 0 else -_pi()
        return float(angle)


def power(x: float, n: int) -> float:
    """`x` to the whole power `n`, correctly rounded. `x ** n` on a float calls the C library's
    `pow`, which differs between platforms in the last bit."""
    return float(Fraction(x) ** n)


def exp(x: float) -> float:
    """`e` to the power `x`, correctly rounded."""
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        return float(Decimal(x).exp())


def exp2(x: float) -> float:
    """2 to the power `x` (any real), correctly rounded."""
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        return float(Decimal(2) ** Decimal(x))


def cbrt(x: float) -> float:
    """The real cube root of `x`, correctly rounded, with the sign of `x`."""
    if x == 0:
        return x
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        root = abs(Decimal(x)) ** (Decimal(1) / 3)
        return float(root if x > 0 else -root)


def hypot(x: float, y: float) -> float:
    """`sqrt(x*x + y*y)`, correctly rounded (the sum is exact before the root)."""
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        return float((Decimal(x) * Decimal(x) + Decimal(y) * Decimal(y)).sqrt())


def real_power(x: float, y: float) -> float:
    """`x` to the real power `y` for `x > 0` (and any `x` when `y` is a whole number), correctly rounded."""
    if y == int(y):
        return power(x, int(y)) if y >= 0 or x != 0 else math_pow_zero(x, y)
    with localcontext() as ctx:
        ctx.prec = _DIGITS
        return float(Decimal(x) ** Decimal(y))


def math_pow_zero(x: float, y: float) -> float:
    """C's `pow(0, negative whole)`: an infinity, the same on every machine."""
    return float("inf")
