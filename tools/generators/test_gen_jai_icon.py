import unittest

import gen_jai_icon as gen


def outline():
    points = gen.simplify(gen.fit(gen.read_outline((gen.ROOT / gen.SOURCE).read_text(encoding="utf-8"))), gen.TOLERANCE)
    return [(round(x, 3), round(y, 3)) for x, y in points]


class JaiIconGeneratorTest(unittest.TestCase):
    def test_pieces_are_convex_and_cover_the_outline(self):
        points = outline()
        pieces = gen.merge(gen.triangulate(points), points)
        self.assertTrue(all(gen.convex(p, points) and len(p) <= gen.MAX_POINTS for p in pieces))
        covered = sum(gen.area([points[i] for i in p]) for p in pieces)
        self.assertAlmostEqual(covered, abs(gen.area(points)), places=6)

    def test_the_logo_fits_the_icon_grid(self):
        self.assertTrue(all(0 <= x <= 16 and 0 <= y <= 16 for x, y in outline()))


if __name__ == "__main__":
    unittest.main()
