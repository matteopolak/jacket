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

    def test_an_import_one_system_needs_is_written_for_every_system(self):
        merged = merge_systems.merge({
            'linux': '#scope_file\n#import "Basic";\nA :: 1;\n',
            'macos': '#scope_file\nA :: 1;\n',
            'windows': '#scope_file\nA :: 1;\n',
        })
        self.assertEqual(merged, '#scope_file\n#import "Basic";\nA :: 1;\n')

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

CPUS = {'x64': 'CPU == .X64', 'arm64': 'CPU == .ARM64', 'x86': 'ARCHITECTURE == .X86'}


def resolve(merged, cpu, conditions=CPUS):
    """The text `merged` stands for on `cpu`: the branches of its top-level `#if` blocks on a condition of `conditions`
    that hold, without blank lines. An `#if` on anything else is part of the declarations and is kept as it is."""
    def known(condition):
        condition = condition.strip()
        if condition.startswith('!(') and condition.endswith(')'):
            return known(condition[2:-1])
        return all(part.strip() in conditions.values() for part in condition.split('||'))

    def holds(condition):
        condition = condition.strip()
        if condition.startswith('!(') and condition.endswith(')'):
            return not holds(condition[2:-1])
        return any(conditions[cpu] == part.strip() for part in condition.split('||'))

    lines, taken, chosen = [], False, True
    inside = False
    verbatim = False
    for line in merged.splitlines():
        if verbatim:
            lines.append(line)
            verbatim = line != '}'
        elif line.startswith('#if ') and not known(line[len('#if '):-len(' {')]):
            lines.append(line)
            verbatim = True
        elif line.startswith('#if '):
            inside = True
            chosen = holds(line[len('#if '):-len(' {')])
            taken = chosen
        elif line.startswith('} else #if '):
            chosen = not taken and holds(line[len('} else #if '):-len(' {')])
            taken = taken or chosen
        elif line.startswith('} else {'):
            chosen = not taken
        elif line == '}' and inside:
            inside, chosen = False, True
        elif chosen:
            lines.append(line[4:] if inside and line.startswith('    ') else line)
    return [line for line in lines if line.strip()]


class ManyCpus(unittest.TestCase):
    TEXTS = {
        'x64': 'A :: 1;\nL :: s64;\nW :: s32;\nC :: 3;\n',
        'arm64': 'A :: 1;\nL :: s64;\nW :: u32;\nC :: 3;\n',
        'x86': 'A :: 1;\nL :: s32;\nW :: s32;\nC :: 3;\nX :: 9;\n',
    }

    def test_each_cpu_gets_back_the_declarations_it_was_read_with(self):
        merged = merge_systems.merge(self.TEXTS, order=['x64', 'arm64', 'x86'], conditions=CPUS)
        for cpu, text in self.TEXTS.items():
            self.assertEqual(sorted(resolve(merged, cpu)), sorted(line for line in text.splitlines() if line.strip()), cpu)

    def test_what_all_cpus_share_is_written_once(self):
        merged = merge_systems.merge(self.TEXTS, order=['x64', 'arm64', 'x86'], conditions=CPUS)
        self.assertEqual(merged.count('A :: 1;'), 1)
        self.assertEqual(merged.count('C :: 3;'), 1)

    def test_identical_readings_are_the_text_itself(self):
        text = 'A :: 1;\nB :: 2;\n'
        self.assertEqual(merge_systems.merge({'x64': text, 'arm64': text, 'x86': text}, order=['x64', 'arm64', 'x86'], conditions=CPUS), text)


class SharedOnce(unittest.TestCase):
    ORDER = ['x64', 'arm64', 'x86']

    def merged(self, texts):
        return merge_systems.merge(texts, order=self.ORDER, conditions=CPUS)

    def test_one_shared_copy_and_a_branch_holding_only_the_differences(self):
        merged = self.merged({
            'x64': 'A :: 1;\nSIZE :: 8;\nB :: 2;\nC :: 3;\n',
            'arm64': 'A :: 1;\nSIZE :: 8;\nB :: 2;\nC :: 3;\n',
            'x86': 'A :: 1;\nSIZE :: 4;\nB :: 2;\nC :: 3;\n',
        })
        self.assertEqual(merged, 'A :: 1;\n#if ARCHITECTURE == .X86 {\n    SIZE :: 4;\n} else {\n    SIZE :: 8;\n}\n\nB :: 2;\nC :: 3;\n')

    def test_differences_that_split_the_cpus_alike_share_a_branch_even_when_apart(self):
        merged = self.merged({
            'x64': 'A :: 1;\nL :: s64;\nB :: 2;\nM :: u64;\nC :: 3;\n',
            'arm64': 'A :: 1;\nL :: s64;\nB :: 2;\nM :: u64;\nC :: 3;\n',
            'x86': 'A :: 1;\nL :: s32;\nB :: 2;\nM :: u32;\nC :: 3;\n',
        })
        self.assertEqual(merged.count('#if'), 1)
        for cpu, text in {'x86': ['L :: s32;', 'M :: u32;'], 'x64': ['L :: s64;', 'M :: u64;']}.items():
            self.assertTrue(set(text) <= set(resolve(merged, cpu)), cpu)
        self.assertEqual(merged.count('B :: 2;'), 1)

    def test_every_branch_is_written_in_the_order_of_the_first_cpu(self):
        texts = {'x64': 'Z :: 1;\nA :: 2;\n', 'arm64': 'Z :: 1;\nA :: 2;\n', 'x86': 'A :: 3;\nZ :: 4;\n'}
        merged = self.merged(texts)
        self.assertEqual(merged, self.merged(texts))
        self.assertEqual(merged, '#if ARCHITECTURE == .X86 {\n    Z :: 4;\n    A :: 3;\n} else {\n    Z :: 1;\n    A :: 2;\n}\n')

    def test_a_declaration_never_moves_across_a_scope_directive(self):
        text = {'x64': '#scope_file\nF :: 1;\n#scope_export\nE :: 1;\n'}
        merged = self.merged({'x64': text['x64'] + 'X :: 1;\n', 'arm64': text['x64'] + 'X :: 1;\n',
                              'x86': '#scope_file\nF :: 2;\n#scope_export\nE :: 2;\nX :: 1;\n'})
        lines = merged.splitlines()
        self.assertLess(lines.index('#scope_file'), lines.index('    F :: 1;'))
        self.assertLess(lines.index('    F :: 2;'), lines.index('#scope_export'))
        self.assertGreater(lines.index('    E :: 2;'), lines.index('#scope_export'))

    def test_layouts_that_differ_only_in_the_value_are_one_declaration(self):
        merged = self.merged({'x64': '#assert(size_of(A) == 8);\n', 'arm64': '#assert(size_of(A) == 8);\n',
                              'x86': '#assert(size_of(A) == 4);\n'})
        self.assertEqual(merged, '#if ARCHITECTURE == .X86 {\n    #assert(size_of(A) == 4);\n} else {\n    #assert(size_of(A) == 8);\n}\n')


class Fold(unittest.TestCase):
    @staticmethod
    def classify(name):
        stem, _, cpu = name[:-len('.jai')].rpartition('-')
        return (stem + '.jai', cpu) if cpu in CPUS else None

    def test_the_readings_of_a_file_become_one_and_other_files_stay(self):
        produced = {'d/linux-x64.jai': 'A :: 1;\n', 'd/linux-arm64.jai': 'A :: 2;\n', 'd/other.jai': 'B :: 1;\n'}
        merged, replaced = merge_systems.fold(produced, self.classify, ['x64', 'arm64'], CPUS)
        self.assertEqual(list(merged), ['d/linux.jai'])
        self.assertEqual(resolve(merged['d/linux.jai'], 'arm64'), ['A :: 2;'])
        self.assertEqual(replaced, ['d/linux-x64.jai', 'd/linux-arm64.jai'])

    def test_groups_of_a_module_are_folded_each_on_its_own(self):
        produced = {'d-x64.jai': 'A :: 1;\n', 'd-arm64.jai': 'A :: 1;\n',
                    'e-x64.jai': 'B :: 1;\n', 'e-arm64.jai': 'B :: 2;\n'}
        merged, _ = merge_systems.fold(produced, self.classify, ['x64', 'arm64'], CPUS)
        self.assertEqual(merged['d.jai'], 'A :: 1;\n')
        self.assertEqual(resolve(merged['e.jai'], 'arm64'), ['B :: 2;'])


    def test_a_declaration_one_system_has_no_comments_for_is_written_once_with_those_of_the_others(self):
        # The comments of an Apple SDK's headers are left out, so the macOS reading of a shared declaration has none.
        plain = 'URL :: "http://a";\n\nB :: struct {\n    x: s32;\n    y: s32;\n}\n'
        documented = '// The site.\nURL :: "http://a";\n\n// B\nB :: struct {\n    // First.\n    x: s32;\n    y: s32; // second\n}\n'
        self.assertEqual(merge_systems.merge({'macos': plain, 'linux': documented, 'windows': documented}), documented)

    def test_a_text_that_looks_like_a_comment_is_part_of_the_declaration(self):
        merged = merge_systems.merge({'macos': 'URL :: "http:";\n', 'linux': 'URL :: "http://a";\n'})
        self.assertIn('"http:"', merged)
        self.assertIn('"http://a"', merged)

    def test_two_different_comments_stay_with_their_systems(self):
        merged = merge_systems.merge({'macos': '// One.\nA :: 1;\n', 'linux': '// Two.\nA :: 1;\n'})
        self.assertIn('// One.', merged)
        self.assertIn('// Two.', merged)


if __name__ == '__main__':
    unittest.main()
