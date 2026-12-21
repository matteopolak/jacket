import re
import unittest

import gen_themes as gen
from toolkit.repo import ROOT


def theme_colors():
    """The `Color` fields of `Theme`, in the order of the struct."""
    text = (ROOT / "stdlib/Extensions/UI/theme.jai").read_text(encoding="utf-8")
    body = text[text.index("Theme :: struct {") :].split("\n}\n")[0]
    return re.findall(r"^\s+(\w+): Color;", body, re.M)


SPEC = dict(
    dark=True,
    ansi=[(i, i, i) for i in range(16)],
    selection=((10, 20, 30), 0.5),
    syntax={name.removeprefix("syntax_"): (1, 2, 3) for name in gen.ROLES if name.startswith("syntax_")},
    **{name: (9, 8, 7) for name in ("background", "sidebar", "editor_surface", "panel", "surface", "surface_raised", "surface_hover", "surface_pressed", "text", "text_muted", "accent", "outline", "outline_strong", "caret", "error", "warning", "success", "info")},
)


class ThemeGeneratorTest(unittest.TestCase):
    def test_roles_are_the_colors_of_the_theme_struct(self):
        self.assertEqual(gen.ROLES, theme_colors())

    def test_every_role_is_written_in_struct_order(self):
        text = gen.render_theme(SPEC)
        self.assertEqual(re.findall(r'"(\w+)":', text), gen.ROLES)
        self.assertIn('"selection": "#0A141E80"', text)

    def test_the_same_palette_gives_the_same_text(self):
        self.assertEqual(gen.render_theme(SPEC), gen.render_theme(dict(SPEC)))

    def test_hex_mix_and_contrast(self):
        self.assertEqual(gen.hexa((255, 128, 0)), "#FF8000")
        self.assertEqual(gen.hexa((0, 0, 255), 0.5), "#0000FF80")
        self.assertEqual(gen.mix((0, 0, 0), (200, 100, 50), 0.5), (100, 50, 25))
        self.assertAlmostEqual(gen.contrast((0, 0, 0), (255, 255, 255)), 21.0)

    def test_comments_and_trailing_commas_are_read(self):
        self.assertEqual(gen.jsonc('{"a": "x//y", // note\n "b": [1, 2,],\n}'), {"a": "x//y", "b": [1, 2]})

    def test_the_declared_outputs_are_the_list_and_a_json_and_license_file_for_each_theme(self):
        expected = [gen.LIST] + [f"{gen.FOLDER}/{i}.{ext}" for i in gen.IDS for ext in ("json", "LICENSE")]
        self.assertEqual(gen.OUTPUTS, expected)


if __name__ == "__main__":
    unittest.main()
