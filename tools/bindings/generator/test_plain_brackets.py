import unittest

import notes


class PlainBrackets(unittest.TestCase):
    def test_a_name_in_brackets_in_a_header_comment_is_not_a_doc_link(self):
        text = '// HOW is [SHUT_RD] = no more receptions.\nSHUT_RD :: 0; // see [IP_MSS]\n'
        self.assertEqual(notes.plain_brackets(text), '// HOW is `SHUT_RD` = no more receptions.\nSHUT_RD :: 0; // see `IP_MSS`\n')

    def test_code_and_brackets_that_are_not_names_stay(self):
        text = 'values: [4] u8; // and [0] and [x y]\nf :: (a: [2] s32);\n'
        self.assertEqual(notes.plain_brackets(text), text)


if __name__ == '__main__':
    unittest.main()
