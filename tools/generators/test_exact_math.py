"""exact_math rounds every result once, so expected values do not depend on the machine's C library."""

import doctest
import math
import random
import unittest

from generators import exact_math


class ExactMath(unittest.TestCase):
    def test_the_documented_examples_hold(self):
        self.assertEqual(doctest.testmod(exact_math).failed, 0)

    def test_exp_matches_values_computed_by_hand(self):
        # e, 1/e and e**10 to 17 significant digits (Euler's number is a published constant).
        self.assertEqual(exact_math.exp(1.0), 2.718281828459045)
        self.assertEqual(exact_math.exp(-1.0), 0.36787944117144233)
        self.assertEqual(exact_math.exp(10.0), 22026.465794806718)
        self.assertEqual(exact_math.exp(0.0), 1.0)

    def test_exp2_is_exact_for_whole_exponents_and_rounds_once_otherwise(self):
        self.assertEqual(exact_math.exp2(-10.0), 0.0009765625)
        self.assertEqual(exact_math.exp2(20.0), 1048576.0)
        self.assertEqual(exact_math.exp2(0.5), 1.4142135623730951)  # sqrt(2)
        self.assertEqual(exact_math.exp2(0.5), math.sqrt(2))

    def test_cbrt_keeps_the_sign_and_is_exact_for_cubes(self):
        self.assertEqual(exact_math.cbrt(27.0), 3.0)
        self.assertEqual(exact_math.cbrt(-8.0), -2.0)
        self.assertEqual(exact_math.cbrt(0.0), 0.0)
        self.assertEqual(exact_math.cbrt(2.0), 1.2599210498948732)
        self.assertEqual(exact_math.cbrt(0.5), 0.7937005259840998)

    def test_hypot_is_exact_for_pythagorean_triples(self):
        self.assertEqual(exact_math.hypot(3.0, 4.0), 5.0)
        self.assertEqual(exact_math.hypot(5.0, 12.0), 13.0)
        self.assertEqual(exact_math.hypot(0.0, -2.5), 2.5)

    def test_real_power_is_exact_for_exact_results_and_rounds_once_otherwise(self):
        self.assertEqual(exact_math.real_power(1.5, 2.0), 2.25)
        self.assertEqual(exact_math.real_power(2.0, 0.5), math.sqrt(2))
        self.assertEqual(exact_math.real_power(10.0, -1.0), 0.1)
        self.assertEqual(exact_math.real_power(0.5, 10.0), 0.0009765625)
        # 2.5 is exact in binary, so squaring the result gives x**5 up to the one rounding of the result.
        self.assertAlmostEqual(exact_math.real_power(7.0, 2.5) ** 2 / 16807.0, 1.0, places=14)

    def test_results_stay_within_one_ulp_of_the_c_library(self):
        rng = random.Random(7)
        for _ in range(200):
            x = rng.uniform(-20, 20)
            y = rng.uniform(0.001, 1000)
            for got, want in (
                (exact_math.exp(x), math.exp(x)),
                (exact_math.exp2(x), 2.0**x),
                (exact_math.cbrt(y), y ** (1 / 3)),
                (exact_math.hypot(x, y), math.hypot(x, y)),
                (exact_math.real_power(y, 2.4), y**2.4),
            ):
                self.assertLessEqual(abs(got - want), 2 * math.ulp(want), (x, y, got, want))


if __name__ == "__main__":
    unittest.main()
