import unittest

from sources import text_audit


def words(text):
    return [t[1] for t in text_audit.tokenize(text) if t[0] == "i"]


class TokenizeTests(unittest.TestCase):
    def test_comments_nested_block_comments_and_here_strings_hold_no_names(self):
        text = "a :: 1; // b\n/* c /* d */ e */ f :: #string END\ng :: 2\nEND\nh := 3;"
        self.assertEqual(words(text), ["a", "f", "h"])

    def test_an_import_directive_is_followed_by_its_module_name(self):
        tokens = text_audit.tokenize('M :: #import "Basic";')
        self.assertEqual(
            [t[:2] for t in tokens],
            [("i", "M"), ("p", "::"), ("d", "#import"), ("s", "Basic")],
        )

    def test_a_string_holds_no_names(self):
        self.assertEqual(words('x := "print(y)";'), ["x"])


if __name__ == "__main__":
    unittest.main()
