import unittest

import generate


class BracketedText(unittest.TestCase):
    def test_a_bracketed_capitalised_note_is_code(self):
        self.assertEqual(generate.quote_bracketed_notes('x :: 1; // [Internal] use'), 'x :: 1; // `[Internal]` use')

    def test_a_shader_attribute_in_double_brackets_is_code(self):
        text = '// include a float output with the [[point_size]] decorator, and [[buffer(14)]].'
        self.assertEqual(generate.quote_bracketed_notes(text),
                         '// include a float output with the `[[point_size]]` decorator, and `[[buffer(14)]]`.')

    def test_brackets_in_code_are_left_alone(self):
        self.assertEqual(generate.quote_bracketed_notes('x: [4] s32; // a [Link](url) and `[Quoted]`'),
                         'x: [4] s32; // a [Link](url) and `[Quoted]`')


if __name__ == '__main__':
    unittest.main()
