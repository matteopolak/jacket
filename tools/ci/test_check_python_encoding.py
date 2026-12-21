import ast
import unittest

import check_python_encoding as check


def found(source):
    return check.problems("x.py", ast.parse(source))


class PythonEncoding(unittest.TestCase):
    def test_a_text_read_or_write_without_an_encoding_is_reported(self):
        self.assertEqual(len(found("p.read_text()\np.write_text('x')\nopen(p)\nopen(p, 'w')\np.open()\n")), 5)

    def test_a_named_encoding_is_accepted(self):
        self.assertEqual(found("p.read_text(encoding='utf-8')\nopen(p, 'w', encoding='utf-8')\np.open('a', encoding='utf-8')\n"), [])

    def test_binary_opens_need_no_encoding(self):
        self.assertEqual(found("open(p, 'rb')\np.open('wb')\nopen(p, mode='ab')\n"), [])

    def test_opens_that_are_not_files_are_ignored(self):
        self.assertEqual(found("tarfile.open(p)\nImage.open('a.png')\nsession.open(path, text)\neditor.open(doc)\n"), [])

    def test_a_subprocess_in_text_mode_without_an_encoding_is_reported(self):
        errors = found("subprocess.run(c, text=True)\nsubprocess.Popen(c, universal_newlines=True)\nsubprocess.check_output(c, text=flag)\n")
        self.assertEqual(len(errors), 3)

    def test_a_subprocess_in_byte_mode_or_with_an_encoding_is_accepted(self):
        self.assertEqual(found("subprocess.run(c)\nsubprocess.run(c, text=False)\nsubprocess.run(c, text=True, encoding='utf-8')\n"), [])

    def test_a_temporary_file_in_text_mode_needs_an_encoding(self):
        self.assertEqual(len(found("tempfile.TemporaryFile(mode='w+')\ntempfile.NamedTemporaryFile('w')\n")), 2)
        self.assertEqual(found("tempfile.TemporaryFile()\ntempfile.NamedTemporaryFile('wb')\ntempfile.TemporaryFile('w+', encoding='utf-8')\n"), [])

    def test_the_repository_passes(self):
        self.assertEqual(check.check(check.ROOT), [])


if __name__ == "__main__":
    unittest.main()
