import unittest

from spec import grammar


class BlockBraceTests(unittest.TestCase):
    def test_a_line_opening_or_closing_a_block_is_read_as_braces(self):
        self.assertEqual(grammar.block_braces("Foo :: struct (\n    a: int;\n)"), "Foo :: struct {\n    a: int;\n}")
        self.assertEqual(grammar.block_braces("for it: xs [\n  f(it);\n]"), "for it: xs {\n  f(it);\n}")

    def test_a_statement_list_in_parentheses_after_a_keyword_is_read_as_a_block(self):
        self.assertEqual(grammar.block_braces("defer (deinit(data); free(data);)"), "defer {deinit(data); free(data);}")

    def test_calls_and_one_line_expressions_stay_as_they_are(self):
        code = "x := f(a, (b + c));\ndefer free(p);"
        self.assertEqual(grammar.block_braces(code), code)

    def test_a_source_cut_off_in_a_block_is_a_fragment(self):
        self.assertTrue(grammar.FRAGMENT.search("expected `}` to end the block, found end of file"))
        self.assertFalse(grammar.FRAGMENT.search("expected `)` to close the parenthesized expression, found `;`"))

    def test_a_claim_that_says_a_block_is_in_parentheses_is_found(self):
        for text in ("Jai permits `Name :: struct (...)` syntax.", "A procedure has a body in parentheses.",
                     "A struct is declared with `Name :: struct (` followed by its fields."):
            self.assertTrue(grammar.PAREN_BLOCK_CLAIM.search(text), text)
        self.assertFalse(grammar.PAREN_BLOCK_CLAIM.search("A struct takes parameters, as in `Foo :: struct (T: Type)`."))

    def test_code_that_runs_at_compile_time_is_not_checked(self):
        self.assertTrue(grammar.RUNS_CODE.search("x :: #run f();"))
        self.assertFalse(grammar.RUNS_CODE.search("defer free(p);"))


if __name__ == "__main__":
    unittest.main()
