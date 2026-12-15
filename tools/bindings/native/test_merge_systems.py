import unittest

import merge_systems


class Pieces(unittest.TestCase):
    def test_a_piece_is_a_declaration_with_its_comment_and_the_blank_lines_after_it(self):
        text = 'A :: 1;\n// B\nB :: struct {\n\n    x: s32;\n}\n\nC :: 3;\n'
        self.assertEqual(merge_systems.pieces(text), ['A :: 1;\n', '// B\nB :: struct {\n\n    x: s32;\n}\n\n', 'C :: 3;\n'])

    def test_each_layout_assertion_is_a_piece(self):
        text = '#scope_file\n#assert(size_of(A) == 4);\n#assert(align_of(A) == 4);\n'
        self.assertEqual(merge_systems.pieces(text), ['#scope_file\n', '#assert(size_of(A) == 4);\n', '#assert(align_of(A) == 4);\n'])


class Merge(unittest.TestCase):
    def test_what_every_system_declares_alike_is_written_once(self):
        text = 'A :: 1;\nB :: 2;\n'
        self.assertEqual(merge_systems.merge({'linux': text, 'macos': text, 'windows': text}), text)

    def test_a_difference_is_one_block_with_the_largest_group_as_the_else(self):
        merged = merge_systems.merge({
            'linux': 'A :: 1;\nT :: s64;\nC :: 3;\n',
            'macos': 'A :: 1;\nT :: s64;\nC :: 3;\n',
            'windows': 'A :: 1;\nT :: s32;\nC :: 3;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if OS == .WINDOWS {\n    T :: s32;\n} else {\n    T :: s64;\n}\n\nC :: 3;\n')

    def test_a_declaration_one_system_has_is_in_a_block_of_its_own(self):
        merged = merge_systems.merge({
            'linux': 'A :: 1;\nC :: 3;\n',
            'macos': 'A :: 1;\nC :: 3;\n',
            'windows': 'A :: 1;\nW :: 2;\nC :: 3;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if OS == .WINDOWS {\n    W :: 2;\n}\n\nC :: 3;\n')

    def test_a_declaration_one_system_lacks_is_in_a_negated_block(self):
        merged = merge_systems.merge({
            'linux': 'A :: 1;\nB :: 2;\n',
            'macos': 'A :: 1;\nB :: 2;\n',
            'windows': 'A :: 1;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if !(OS == .WINDOWS) {\n    B :: 2;\n}\n')

    def test_three_different_readings_are_a_chain_of_conditions(self):
        merged = merge_systems.merge({'linux': 'A :: 1;\n', 'macos': 'A :: 2;\n', 'windows': 'A :: 3;\n'})
        self.assertEqual(merged, '#if OS == .LINUX {\n    A :: 1;\n} else #if OS == .MACOS {\n    A :: 2;\n} else {\n    A :: 3;\n}\n')

    def test_assertions_around_a_difference_are_matched_one_by_one(self):
        head = '#scope_file\n#assert(size_of(A) == 4);\n'
        merged = merge_systems.merge({
            'linux': head + '#assert(size_of(B) == 8);\n#assert(size_of(C) == 4);\n',
            'macos': head + '#assert(size_of(B) == 8);\n#assert(size_of(C) == 4);\n',
            'windows': head + '#assert(size_of(B) == 4);\n#assert(size_of(C) == 4);\n',
        })
        self.assertEqual(merged, head + '#if OS == .WINDOWS {\n    #assert(size_of(B) == 4);\n} else {\n'
                         '    #assert(size_of(B) == 8);\n}\n\n#assert(size_of(C) == 4);\n')

    def test_c_source_is_selected_with_the_preprocessor(self):
        merged = merge_systems.merge({
            'linux': 'int a(void);\nint b(void);\n',
            'macos': 'int a(void);\nint b(void);\n',
            'windows': 'int a(void);\nint c(void);\n',
        }, conditions=merge_systems.C_CONDITIONS)
        self.assertEqual(merged, 'int a(void);\n#if defined(_WIN32)\nint c(void);\n#else\nint b(void);\n#endif\n')

    def test_a_c_branch_for_no_system_is_a_negated_condition(self):
        merged = merge_systems.merge({
            'linux': 'int a(void);\nint b(void);\n',
            'macos': 'int a(void);\nint b(void);\n',
            'windows': 'int a(void);\n',
        }, conditions=merge_systems.C_CONDITIONS)
        self.assertEqual(merged, 'int a(void);\n#if !(defined(_WIN32))\nint b(void);\n#endif\n')


if __name__ == '__main__':
    unittest.main()
