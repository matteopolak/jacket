import tempfile
import unittest
from pathlib import Path

import scalegen
from bench import scaling


class Fit(unittest.TestCase):
    def points(self, power: float, fixed: int = 1000):
        return [(n, int(fixed + 5 * n**power)) for n in (100, 200, 400, 800)]

    def test_linear_cost_has_exponent_one(self):
        points = self.points(1.0)
        self.assertAlmostEqual(scaling.fit_exponent(points, (0, 1000)), 1.0, places=2)

    def test_quadratic_cost_has_exponent_two(self):
        points = self.points(2.0)
        self.assertAlmostEqual(scaling.fit_exponent(points, (0, 1000)), 2.0, places=2)

    def test_a_floor_size_is_subtracted_from_the_size_too(self):
        points = [(500 + n, 1000 + 5 * n) for n in (100, 200, 400, 800)]
        self.assertAlmostEqual(scaling.fit_exponent(points, (500, 1000)), 1.0, places=2)

    def test_a_late_quadratic_term_shows_in_the_last_step(self):
        points = [(n, 10_000 + 100 * n + n * n) for n in (100, 200, 400, 800)]
        self.assertGreater(scaling.last_step_exponent(points, (0, 10_000)), scaling.fit_exponent(points, (0, 10_000)))

    def test_sizes_that_add_nothing_are_rejected(self):
        with self.assertRaises(ValueError):
            scaling.fit_exponent([(100, 900), (200, 950)], (0, 1000))


class Judging(unittest.TestCase):
    def test_a_linear_shape_passes_and_a_quadratic_one_fails(self):
        linear = scaling.judge("a", 1.3, "", (0, 1000), [(n, 1000 + 50 * n) for n in (100, 200, 400, 800)])
        quadratic = scaling.judge("b", 1.3, "", (0, 1000), [(n, 1000 + 50 * n + n * n) for n in (100, 200, 400, 800)])
        self.assertFalse(linear.failed)
        self.assertTrue(quadratic.failed)

    def test_sizes_too_small_to_measure_fail(self):
        result = scaling.judge("a", 1.3, "", (0, 1000), [(n, 1000 + n) for n in (1, 2, 4, 8)])
        self.assertTrue(result.failed)
        self.assertIn("raise its sizes", result.error)

    def test_a_shape_may_set_its_own_limit(self):
        points = [(n, 1000 + 50 * n + n * n) for n in (100, 200, 400, 800)]
        self.assertFalse(scaling.judge("b", 1.9, "", (0, 1000), points).failed)


class Counters(unittest.TestCase):
    def test_cachegrind_and_perf_output(self):
        self.assertEqual(scaling.parse_count("valgrind", "==1== I   refs:      1,234\n"), 1234)
        self.assertEqual(scaling.parse_count("perf", "5678,,instructions:u,100,100.00,,\n"), 5678)
        self.assertIsNone(scaling.parse_count("perf", "nothing"))


class Shapes(unittest.TestCase):
    def test_every_shape_generates_its_floor_and_sizes(self):
        for shape in scalegen.SHAPES:
            for size in [shape.floor, *shape.sizes()]:
                with self.subTest(shape=shape.name, size=size), tempfile.TemporaryDirectory() as scratch:
                    entry = scalegen.write(shape, size, Path(scratch))
                    self.assertTrue(entry.is_file(), entry)
                    if shape.line:
                        self.assertGreaterEqual(shape.line(shape.make(size)), 1)

    def test_sizes_double(self):
        for shape in scalegen.SHAPES:
            sizes = shape.sizes()
            self.assertEqual(sizes, [sizes[0] * 2**k for k in range(len(sizes))])
            self.assertLess(shape.floor, sizes[0])

    def test_names_are_unique(self):
        self.assertEqual(len(scalegen.BY_NAME), len(scalegen.SHAPES))

    def test_a_limit_above_the_default_says_why(self):
        for shape in scalegen.SHAPES:
            with self.subTest(shape=shape.name):
                self.assertEqual(bool(shape.bound), shape.limit > scalegen.DEFAULT_LIMIT)
