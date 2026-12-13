import unittest

import generate


class GroupFiles(unittest.TestCase):
    def test_a_group_file_is_named_for_its_module_file_and_the_group(self):
        self.assertEqual(generate.group_file('declarations.jai', 'prototypes'), 'declarations-prototypes.jai')
        self.assertEqual(generate.group_file('declarations/windows.jai', 'debug'), 'declarations/windows-debug.jai')

    def test_the_groups_of_the_generated_modules_are_unique_files(self):
        names = ['declarations.jai', 'declarations/windows.jai']
        files = {generate.group_file(name, group) for name in names for group in ('prototypes', 'debug')}
        self.assertEqual(len(files), 4)
        self.assertFalse(files & set(names))


if __name__ == '__main__':
    unittest.main()
